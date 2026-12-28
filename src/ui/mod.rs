//! GPUI owns the visible windows. A hidden Windows session window receives
//! shortcuts, tray commands, power notifications and setup's safe exit request.
mod dialog;
mod kit;
mod language;
mod microphone;
mod overlay;
mod paint;
mod tray;
mod windows;
use crate::{
    engine::{Event, Mode, Recording},
    input::down,
    speech::{self, Language},
    updates,
};
use gpui::AppContext;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};
use windows::*;
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*},
        UI::{
            Controls::Dialogs::*,
            Input::KeyboardAndMouse::*,
            Shell::{NIM_ADD, NIM_DELETE, NIM_MODIFY},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const WIDTH: i32 = 844;
const HEIGHT: i32 = 602;
const DICTATE: usize = 101;
const MEETING: usize = 102;
const RECORD: usize = 103;
const PAUSE: usize = 104;
const COPY: usize = 105;
const SAVE: usize = 106;
const LANGUAGE: usize = 107;
const ABOUT: usize = 110;
const CHECK: usize = 111;
const AUTO: usize = 112;
const SETTINGS: usize = 113;
const MIC: usize = 114;
const STARTUP: usize = 115;
const IMPORT: usize = 116;
const SOUND: usize = 117;
const PRIVACY: usize = 118;
const DISMISS_LANGUAGE: usize = 119;
const CLOSE_GUIDE: usize = 121;
const AUDIO_HELP: usize = 122;
const PROBE: usize = 123;
const COPY_APP: usize = 124;
const TRAY_MENU: usize = 125;
const FIRST_LANGUAGE: usize = 1000;
const HOTKEY: i32 = 1;
const LIVE: usize = 1;
const UPDATES: usize = 2;

fn timestamp(s: usize) -> String {
    format!("{:02}:{:02}", s / 60, s % 60)
}
fn msg(parent: HWND, s: &str, kind: u32) -> i32 {
    unsafe { MessageBoxW(parent, wide(s).as_ptr(), w!("ChimeKey"), kind) }
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}

struct App {
    hwnd: HWND,
    overlay: HWND,
    session: HWND,
    words: Vocabulary,
    dialog: Option<dialog::Native>,
    audio_guide: Option<dialog::Guide>,
    draft: gpui::SharedString,
    scroll: gpui::ScrollHandle,
    include_mic: bool,
    awaiting_permission: bool,
    startup: bool,
    auto: bool,
    about: bool,
    choices: Vec<Language>,
    language_menu: Option<language::Menu>,
    tray_ready: bool,
    hotkey: bool,
    meeting: bool,
    settings: bool,
    selected: usize,
    active: Option<Recording>,
    seconds: usize,
    status: String,
    error: bool,
    sound_error: Option<bool>,
    goal_levels: [f32; 2],
    animated: bool,
    mic_level: f32,
    output_level: f32,
    original: String,
    update_task: Option<updates::Task>,
    automatic: bool,
    next_check: Instant,
    installed: bool,
}

impl App {
    fn new(hwnd: HWND, session: HWND) -> Self {
        let choices = speech::installed(&speech::model_dir());
        let hotkey = cfg!(test)
            || unsafe {
                RegisterHotKey(
                    session,
                    HOTKEY,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_SPACE as u32,
                ) != 0
            };
        let initial = choices
            .iter()
            .position(|i| i.name == "English")
            .unwrap_or(0);
        let status = if choices.is_empty() {
            "No language packs found. See README for setup."
        } else if !hotkey {
            "Shortcut in use. Click Start to dictate into ChimeKey."
        } else {
            "Ready. Speech stays on this device."
        };
        let app = Self {
            hwnd,
            overlay: null_mut(),
            session,
            words: Vocabulary::new(hwnd, session),
            dialog: None,
            audio_guide: None,
            draft: Default::default(),
            scroll: Default::default(),
            include_mic: false,
            awaiting_permission: false,
            about: false,
            auto: updates::auto_enabled(),
            startup: tray::enabled(),
            tray_ready: false,
            hotkey,
            meeting: false,
            settings: false,
            selected: initial,
            language_menu: None,
            active: None,
            seconds: 0,
            status: status.into(),
            error: choices.is_empty(),
            sound_error: None,
            goal_levels: [0.; 2],
            animated: kit::animations(),
            mic_level: 0.,
            output_level: 0.,
            choices,
            original: String::new(),
            update_task: None,
            automatic: false,
            next_check: Instant::now(),
            installed: false,
        };
        app.controls();
        app
    }

    fn has_text(&self) -> bool {
        !self.draft.is_empty()
    }
    fn select_language(&mut self, index: usize) {
        self.dismiss_languages();
        self.selected = index;
        redraw(self.hwnd);
    }

    fn toggle_startup(&mut self, on: bool) {
        if tray::startup(on).is_ok() {
            self.status(
                if on {
                    "ChimeKey will start in the tray when you sign in."
                } else {
                    "Start with Windows is off."
                },
                false,
            );
        } else {
            tray::show(self.hwnd);
            self.status(
                "Could not update startup. Check for another installation.",
                true,
            );
        }
        self.startup = tray::enabled();
        redraw(self.hwnd);
    }

    fn importing(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|r| matches!(r.mode, Mode::Import))
    }

    fn tray_tip(&self) -> &'static str {
        match &self.active {
            Some(a) if a.control.stopped() => "ChimeKey · Finishing",
            Some(a) if a.control.paused() => "ChimeKey · Meeting paused",
            Some(_) if self.importing() => "ChimeKey · Transcribing WAV",
            Some(a) if a.mode.is_meeting() => "ChimeKey · Meeting",
            Some(_) => "ChimeKey · Dictation",
            None if self.hotkey => "ChimeKey · Hold Ctrl + Alt + Space to dictate",
            None => "ChimeKey · Open to dictate",
        }
    }

    fn controls(&self) {
        if self.tray_ready {
            tray::notify(self.session, NIM_MODIFY, self.tray_tip());
        }
        self.words.show(
            self.settings
                && !self.about
                && self.language_menu.is_none()
                && self.audio_guide.is_none(),
        );
        redraw(self.hwnd);
    }

    fn close_to_tray(&mut self) {
        self.audio_guide = None;
        self.dismiss_languages();
        // Closing must never leave a live mic or loopback running out of sight.
        // A WAV import has no live input and can safely finish in the tray.
        if !self.importing() && self.active.as_ref().is_some_and(|r| !r.control.stopped()) {
            self.stop(false);
        }
        self.tray_ready = tray::notify(self.session, NIM_MODIFY, self.tray_tip())
            || tray::notify(self.session, NIM_ADD, self.tray_tip());
        // Keep a way back to the window while Explorer is unavailable.
        unsafe {
            ShowWindow(
                self.hwnd,
                if self.tray_ready {
                    SW_HIDE
                } else {
                    SW_MINIMIZE
                },
            );
        }
    }
    fn status(&mut self, text: &str, error: bool) {
        self.status = text.to_owned();
        self.error = error;
        self.sound_error = if error && text.starts_with("Mic ") {
            Some(true)
        } else if error && text.starts_with("Computer audio ") {
            Some(false)
        } else {
            None
        };

        redraw(self.hwnd);
    }

    fn shortcut_status(&self) {
        if unsafe { GetForegroundWindow() } == self.hwnd {
            overlay::hide(self.overlay);
            return;
        }
        let (title, detail) = if self.sound_error.is_some() {
            (
                "Microphone unavailable",
                "Open ChimeKey to check Windows Sound.",
            )
        } else if self.error {
            ("Dictation interrupted", "Open ChimeKey for details.")
        } else if self.status.starts_with("Cancelled") {
            ("Dictation cancelled", "Your previous text is unchanged.")
        } else if self.status.starts_with("Text sent") {
            ("Text inserted", "Check your text before sending.")
        } else if self.status.starts_with("No speech") {
            (
                "No speech detected",
                "Hold Ctrl + Alt + Space to try again.",
            )
        } else {
            (
                "Review your dictation",
                "Open ChimeKey to check or copy the draft.",
            )
        };
        overlay::show(self.overlay, title, detail, self.error);
    }

    fn start(&mut self, shortcut: bool) {
        if self.active.is_some() || self.awaiting_permission {
            return;
        }
        self.dismiss_languages();
        let index = self.selected;
        if self.audio_guide.is_some() || self.choices.get(index).is_none() {
            return;
        }
        let mode = if shortcut {
            self.about = false;
            self.settings = false;
            self.meeting = false;
            Mode::Dictation {
                target: Some(unsafe { GetForegroundWindow() } as usize),
            }
        } else if self.meeting {
            let mic = self.include_mic;
            let message = if mic {
                "Start transcribing your microphone and all computer audio?\n\nOther apps and notifications can be heard. Muting in the call will not mute ChimeKey.\n\nChoose OK only if everyone has agreed."
            } else {
                "Start transcribing all computer audio?\n\nYour microphone will stay off. Other apps and notifications can be heard.\n\nChoose OK only if everyone has agreed."
            };
            self.native(
                move |app| {
                    msg(
                        app.hwnd,
                        message,
                        MB_OKCANCEL | MB_ICONINFORMATION | MB_DEFBUTTON2,
                    )
                },
                move |app, answer| {
                    if answer == IDOK {
                        app.begin_live(Mode::Meeting { mic });
                    }
                },
            );
            return;
        } else {
            Mode::Dictation { target: None }
        };
        self.begin_live(mode);
    }

    fn begin_live(&mut self, mode: Mode) {
        let Some(language) = self.choices.get(self.selected).cloned() else {
            return;
        };
        if mode.uses_mic() && !self.check_microphone() {
            return;
        }
        self.begin(Recording::start(mode, language, self.words.text()));
    }

    fn begin(&mut self, recording: Recording) {
        let shortcut = recording.mode.shortcut();
        self.original = self.draft.to_string();
        self.about = false;
        self.draft = Default::default();
        self.seconds = 0;
        self.active = Some(recording);
        if shortcut {
            unsafe {
                KillTimer(self.session, HIDE);
            }
            overlay::show(
                self.overlay,
                "Getting ready",
                "Wait for the listening indicator.",
                false,
            );
        }
        unsafe {
            SetTimer(self.session, LIVE, 16, None);
        }
        self.status(
            if self.importing() {
                "Transcribing WAV on this PC…"
            } else {
                "Getting ready…"
            },
            false,
        );
        self.controls();
    }

    fn stop(&mut self, cancel: bool) {
        let cancel = cancel || self.importing();
        if let Some(rec) = &self.active {
            if cancel {
                rec.control.cancel()
            } else {
                rec.control.stop()
            }
            if rec.mode.shortcut() {
                overlay::show(
                    self.overlay,
                    "Finishing dictation",
                    "Processing speech on this PC.",
                    false,
                );
            }
            self.status(
                if cancel {
                    "Cancelling…"
                } else {
                    "Finishing transcript…"
                },
                false,
            );
            self.controls();
        }
    }

    fn set_draft(&mut self, text: &str) {
        self.draft = text.replace("\r\n", "\n").into();
        self.scroll.scroll_to_bottom();
        redraw(self.hwnd);
    }

    fn tick(&mut self) {
        let Some(active) = &self.active else { return };
        if !active.control.stopped() {
            if down(VK_ESCAPE) {
                self.stop(true);
            } else if active.mode.shortcut() && !down(VK_SPACE) {
                self.stop(false);
            }
        }
        if let Some(active) = &self.active {
            let smooth = |now: f32, target: f32| {
                if self.animated {
                    now + (target - now) * if target > now { 0.47 } else { 0.19 }
                } else {
                    target
                }
            };
            let next = smooth(self.mic_level, self.goal_levels[0]);
            let output = smooth(self.output_level, self.goal_levels[1]);
            if (next - self.mic_level).abs() + (output - self.output_level).abs() > 0.0002 {
                self.mic_level = next;
                self.output_level = output;
                if active.mode.shortcut() {
                    overlay::level(self.overlay, next);
                }
                if unsafe { IsWindowVisible(self.hwnd) } != 0 {
                    redraw(self.hwnd);
                }
            }
        }
        while let Some(active) = &self.active {
            let evt = match active.events.try_recv() {
                Ok(e) => e,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    Event::End(Err("The recording worker stopped.".into()))
                }
            };
            match evt {
                Event::Listening if !active.control.stopped() => {
                    if active.mode.shortcut() {
                        overlay::show(
                            self.overlay,
                            "Listening",
                            "Release Space to finish   •   Esc to cancel",
                            false,
                        );
                    }
                    self.status("Listening. Press Esc to cancel.", false);
                }
                Event::Listening => {}
                Event::Levels {
                    mic,
                    output,
                    seconds,
                    gap,
                } => {
                    self.goal_levels = [mic, output];
                    self.seconds = seconds;
                    if gap {
                        self.status("Audio gap detected. Check your transcript.", true);
                    }
                    redraw(self.hwnd);
                }
                Event::Transcript(text) => {
                    if !text.is_empty() && !active.control.cancelled() {
                        self.set_draft(&text);
                    }
                }
                Event::End(outcome) => {
                    let cancelled = active.control.cancelled();
                    let via_key = active.mode.shortcut();
                    self.active = None;
                    unsafe {
                        KillTimer(self.session, LIVE);
                    }
                    self.goal_levels = [0.; 2];
                    self.mic_level = 0.;
                    self.output_level = 0.;
                    if cancelled || !self.has_text() {
                        self.draft = std::mem::take(&mut self.original).into();
                    }
                    if cancelled {
                        self.status("Cancelled. Your previous transcript is unchanged.", false);
                    } else {
                        match outcome {
                            Ok(s) => self.status(&s, false),
                            Err(s) if s.starts_with("Mic access denied") => {
                                self.mic_settings_prompt()
                            }
                            Err(s) => self.status(&s, true),
                        }
                    }
                    self.original = String::new();
                    self.controls();
                    if via_key {
                        self.shortcut_status();
                        unsafe {
                            SetTimer(self.session, HIDE, 2300, None);
                        }
                    }
                }
            }
        }
    }
    fn check(&mut self, automatic: bool) {
        if self.update_task.is_some() || self.installed || self.active.is_some() {
            return;
        }
        self.automatic = automatic;
        self.next_check = Instant::now() + Duration::from_secs(86400);
        self.update_task = Some(updates::start(None));
        if !automatic {
            self.status("Checking GitHub Releases…", false);
        }
        self.controls();
    }

    fn update_tick(&mut self) {
        if self.active.is_some() || self.awaiting_permission || self.audio_guide.is_some() {
            return;
        }
        let Some(task) = &self.update_task else {
            if !self.installed && Instant::now() >= self.next_check && self.auto {
                self.check(true)
            }
            return;
        };
        let result = match task.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Update request ended early.".into()),
        };
        self.update_task = None;
        match result {
            Ok(updates::Status::NoRelease) => {
                if !self.automatic {
                    self.status("No update has been published on GitHub yet.", false);
                }
            }
            Ok(updates::Status::Current) => {
                if !self.automatic {
                    self.status("You have the latest version of ChimeKey.", false);
                }
            }
            Ok(updates::Status::Available(release)) => {
                let question = format!(
                    "Install ChimeKey {}?\n\nYour current session will stay open. The new version starts the next time you open ChimeKey.",
                    release.version
                );
                if self.automatic {
                    self.download(release);
                } else {
                    self.native(
                        move |app| {
                            msg(
                                app.hwnd,
                                &question,
                                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                            )
                        },
                        move |app, answer| {
                            if answer == IDYES {
                                app.download(release);
                            } else {
                                app.status("Update postponed.", false);
                            }
                        },
                    );
                }
            }
            Ok(updates::Status::Downloaded(release, bytes)) => {
                match updates::install(&release, &bytes) {
                    Ok(()) => {
                        self.installed = true;
                        self.status(
                            "Update installed. Quit from the tray and reopen ChimeKey.",
                            false,
                        );
                    }
                    Err(err) => self.status(&err, true),
                }
            }
            Err(e) => self.status(&e, true),
        }
        self.controls();
    }

    fn download(&mut self, release: updates::Release) {
        self.update_task = Some(updates::start(Some(release)));
        self.status("Downloading an update from GitHub…", false);
    }

    fn action(&mut self, id: usize) {
        if self.audio_guide.is_some() {
            self.guide_action(id);
            return;
        }
        if id == LANGUAGE && self.active.is_none() && !self.awaiting_permission {
            self.toggle_languages();
            return;
        }
        if self.language_menu.is_some() {
            if id == language::UZBEK_ROW {
                self.select_uzbek();
                return;
            }
            if let Some(index) = id.checked_sub(FIRST_LANGUAGE)
                && index < self.choices.len()
            {
                self.select_language(index);
                return;
            }
            self.dismiss_languages();
        }
        match id {
            SETTINGS if self.active.is_none() => {
                self.about = false;
                self.settings = !self.settings;
                self.controls();
            }
            DICTATE | MEETING if self.active.is_none() => {
                self.about = false;
                self.settings = false;
                if self.sound_error.is_some() && self.meeting != (id == MEETING) {
                    self.status("Ready. Speech stays on this device.", false);
                }
                self.meeting = id == MEETING;
                self.controls();
            }
            RECORD => {
                if self.active.is_some() {
                    self.stop(false)
                } else {
                    self.start(false)
                }
            }
            PAUSE => {
                if let Some(rec) = &self.active {
                    rec.control.toggle_pause();
                    let paused = rec.control.paused();
                    self.mic_level = 0.;
                    self.output_level = 0.;
                    self.status(
                        if paused {
                            "Paused. Press Resume to continue."
                        } else {
                            "Listening. Press Esc to cancel."
                        },
                        false,
                    );
                    self.controls();
                }
            }
            COPY => {
                if self.has_text() {
                    copy_text(self.draft.to_string());
                    self.status("Transcript copied.", false);
                } else {
                    self.status("There’s no transcript to copy yet.", false);
                }
            }
            AUDIO_HELP if self.active.is_none() => {
                if let Some(mic) = self.sound_error {
                    self.audio_guide = Some(dialog::Guide::help(mic));
                    self.controls();
                }
            }
            TRAY_MENU if !self.tray_ready => unsafe {
                PostMessageW(self.session, tray::CALLBACK, 1, WM_RBUTTONUP as isize);
            },
            SOUND | PRIVACY if self.active.is_none() => self.open_settings(id == PRIVACY),
            IMPORT if self.active.is_none() => self.import_wav(),
            SAVE if self.active.is_none() => self.save(),
            CHECK => self.check(false),
            STARTUP => self.toggle_startup(!self.startup),
            MIC if self.active.is_none() => {
                self.include_mic = !self.include_mic;
                self.controls();
            }
            AUTO => {
                let enabled = !self.auto;
                if updates::set_auto(enabled).is_ok() {
                    self.auto = enabled;
                    self.status(
                        if enabled {
                            "Auto-update is on. Updates install while idle."
                        } else {
                            "Automatic updates are off."
                        },
                        false,
                    );
                    self.next_check = Instant::now();
                } else {
                    self.status("Could not save this preference.", true);
                }
            }
            ABOUT if self.active.is_none() => {
                self.about = !self.about;
                self.controls();
            }
            _ => {}
        }
    }
}
const HIDE: usize = 3;
static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let explorer_restarted = message != 0 && TASKBAR.get() == Some(&message);
        match message {
            tray::CALLBACK if wp == 1 && lp as u32 == WM_RBUTTONUP => {
                tray::menu(hwnd);
                dialog::run_pending();
                return 0;
            }
            // Setup may close an idle session, but never discard an unsaved draft,
            // vocabulary, or an active capture. A modal dialog also blocks exit.
            crate::installation::REQUEST_EXIT => {
                let ready = APP.with(|cell| {
                    cell.try_borrow_mut().is_ok_and(|s| {
                        s.as_ref().is_some_and(|app| {
                            app.active.is_none()
                                && !app.awaiting_permission
                                && app.update_task.is_none()
                                && !app.has_text()
                                && app.words.text().is_empty()
                        })
                    })
                });
                return if ready {
                    DestroyWindow(hwnd) as isize
                } else {
                    0
                };
            }
            WM_DESTROY => {
                tray::notify(hwnd, NIM_DELETE, "");
                WTSUnRegisterSessionNotification(hwnd);
                UnregisterHotKey(hwnd, HOTKEY);
                PostQuitMessage(0);
                return 0;
            }
            _ if explorer_restarted
                || matches!(
                    message,
                    WM_COMMAND
                        | microphone::RESULT
                        | WM_TIMER
                        | WM_HOTKEY
                        | WM_WTSSESSION_CHANGE
                        | WM_POWERBROADCAST
                        | WM_CLOSE
                        | tray::CALLBACK
                        | tray::SHOW
                        | WM_SIZE
                ) =>
            {
                let handled = APP.with(|cell| {
                    // Message boxes and save dialogs run nested message loops.
                    let Ok(mut state) = cell.try_borrow_mut() else {
                        return true;
                    };
                    let Some(app) = state.as_mut() else {
                        return false;
                    };
                    match message {
                        _ if explorer_restarted => {
                            app.tray_ready = tray::notify(hwnd, NIM_ADD, app.tray_tip());
                            if !app.tray_ready {
                                tray::show(app.hwnd);
                            }
                        }
                        tray::SHOW => tray::show(app.hwnd),
                        tray::CALLBACK if wp == 1 && lp as u32 == WM_LBUTTONUP => {
                            tray::show(app.hwnd)
                        }
                        WM_SIZE
                            if wp == SIZE_MINIMIZED as usize
                                && app.tray_ready
                                && app.active.is_none() =>
                        {
                            ShowWindow(app.hwnd, SW_HIDE);
                        }
                        microphone::RESULT => app.permission_result(wp == 1),
                        WM_COMMAND
                            if !app.awaiting_permission
                                && (IsWindowVisible(app.hwnd) != 0 || wp == DISMISS_LANGUAGE) =>
                        {
                            app.action(wp & 0xffff)
                        }
                        WM_HOTKEY if wp == HOTKEY as usize && down(VK_SPACE) => app.start(true),
                        WM_TIMER if wp == LIVE => app.tick(),
                        WM_TIMER if wp == UPDATES => {
                            if !app.tray_ready {
                                app.tray_ready = tray::notify(hwnd, NIM_ADD, app.tray_tip())
                                    || tray::notify(hwnd, NIM_MODIFY, app.tray_tip());
                                if app.tray_ready {
                                    if IsIconic(app.hwnd) != 0 {
                                        ShowWindow(app.hwnd, SW_HIDE);
                                    }
                                    redraw(app.hwnd);
                                }
                            }
                            app.poll_guide();
                            app.update_tick();
                        }
                        WM_TIMER if wp == HIDE => {
                            KillTimer(hwnd, HIDE);
                            if !app.active.as_ref().is_some_and(|a| a.mode.shortcut()) {
                                overlay::hide(app.overlay);
                            }
                        }
                        WM_WTSSESSION_CHANGE if wp == WTS_SESSION_LOCK as usize => app.stop(true),
                        WM_POWERBROADCAST if wp == PBT_APMSUSPEND as usize => app.stop(true),
                        WM_CLOSE => app.close_to_tray(),
                        _ => return false,
                    }
                    true
                });
                if handled {
                    if matches!(message, WM_COMMAND | WM_HOTKEY | WM_TIMER) {
                        dialog::run_pending();
                    }
                    return 0;
                }
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wp, lp)
    }
}

pub fn run() {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = w!("ChimeKey.Session");
        let background = std::env::args_os().any(|a| a == "--background");
        let existing = FindWindowW(class, null());
        if std::env::args_os().any(|a| a == "--tray-status") {
            std::process::exit(if !existing.is_null() && tray::registered(existing) {
                0
            } else {
                1
            });
        }
        if !crate::elevation::approved(background) {
            return;
        }
        if std::env::args_os().any(|a| a == "--enable-startup") && tray::startup(true).is_err() {
            std::process::exit(2);
        }
        if !existing.is_null() {
            if !background {
                PostMessageW(existing, tray::SHOW, 0, 0);
            }
            return;
        }
        TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        let wc = WNDCLASSW {
            hInstance: instance,
            hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
            lpszClassName: class,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }

        let session = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!("ChimeKey session"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if session.is_null() {
            return;
        }
        let gui = match kit::application() {
            Ok(app) => app,
            Err(e) => {
                msg(
                    null_mut(),
                    &format!("Unable to start the Windows interface. {e}"),
                    MB_ICONERROR,
                );
                return;
            }
        };
        gui.run(move |cx| {
            windows::connect(cx);
            let open = cx.open_window(
                kit::options(cx, "ChimeKey", WIDTH as f32, HEIGHT as f32),
                move |window, cx| {
                    let hwnd = kit::hwnd(window);
                    kit::place(hwnd, WIDTH as f32, HEIGHT as f32);
                    window.bounds_changed(cx);
                    window.on_window_should_close(cx, move |_, _| {
                        PostMessageW(session, WM_CLOSE, 0, 0);
                        false
                    });
                    let mut app = App::new(hwnd, session);
                    app.tray_ready = tray::notify(session, NIM_ADD, app.tray_tip());
                    let visible = !background || !app.tray_ready;
                    APP.with(|c| c.replace(Some(app)));
                    WTSRegisterSessionNotification(session, NOTIFY_FOR_THIS_SESSION);
                    SetTimer(session, UPDATES, 1000, None);
                    if visible {
                        tray::show(hwnd);
                    }
                    cx.new(|_| paint::Screen::new())
                },
            );
            cx.spawn(async move |cx| {
                if let Err(e) = open.await {
                    msg(
                        null_mut(),
                        &format!("ChimeKey could not open its DirectX window. {e}"),
                        MB_ICONERROR,
                    );
                    cx.update(|cx| cx.quit());
                    return;
                }
                let opts = cx.update(overlay::options);
                if let Ok(pill) = cx.open_window(opts, overlay::create).await {
                    let _ = pill.update(cx, |_, w, _| {
                        APP.with_borrow_mut(|app| {
                            if let Some(app) = app {
                                app.overlay = kit::hwnd(w);
                            }
                        });
                    });
                }
            })
            .detach();
        });
        if IsWindow(session) != 0 {
            DestroyWindow(session);
        }
        APP.take();
        windows::disconnect();
    }
}
