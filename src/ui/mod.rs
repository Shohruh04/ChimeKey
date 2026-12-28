//! Window and control handles belong to the creating UI thread.
mod motion;
mod paint;
mod shapes;
mod tray;

use crate::{
    engine::{Event, Mode, Recording},
    input::down,
    speech::{self, Language},
    updates,
};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            RemoteDesktop::*,
            SystemServices::{SS_CENTER, SS_CENTERIMAGE},
        },
        UI::{
            Controls::{Dialogs::*, *},
            HiDpi::*,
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
const DRAFT: usize = 108;
const WORDS: usize = 109;
const ABOUT: usize = 110;
const CHECK: usize = 111;
const AUTO: usize = 112;
const SETTINGS: usize = 113;
const MIC: usize = 114;
const STARTUP: usize = 115;
const IMPORT: usize = 116;
const HOTKEY: i32 = 1;
const LIVE: usize = 1;
const UPDATES: usize = 2;

#[derive(Clone, Copy)]
struct Scale(i32);
impl Scale {
    fn px(self, x: i32) -> i32 {
        (x * self.0 + 48) / 96
    }
    fn rect(self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn set_text(hwnd: HWND, s: &str) {
    unsafe {
        SetWindowTextW(hwnd, wide(s).as_ptr());
    }
}
fn window_text(hwnd: HWND) -> String {
    unsafe {
        let mut buf = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}
fn timestamp(s: usize) -> String {
    format!("{:02}:{:02}", s / 60, s % 60)
}
fn msg(parent: HWND, s: &str, kind: u32) -> i32 {
    unsafe { MessageBoxW(parent, wide(s).as_ptr(), w!("ChimeKey"), kind) }
}
fn redraw(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
fn ctrl(h: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(h, id as i32) }
}
fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, msg, w, l) }
}

thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}

struct App {
    hwnd: HWND,
    overlay: HWND,
    scale: Scale,
    fonts: paint::Fonts,
    choices: Vec<Language>,
    tray_ready: bool,
    hotkey: bool,
    meeting: bool,
    settings: bool,
    selected: usize,
    active: Option<Recording>,
    seconds: usize,
    status: String,
    error: bool,
    mic_level: f32,
    output_level: f32,
    original: String,
    update_task: Option<updates::Task>,
    automatic: bool,
    next_check: Instant,
    installed: bool,
}

impl App {
    fn new(hwnd: HWND, s: Scale) -> Self {
        let fonts = paint::Fonts::new(s);
        let choices = speech::installed(&speech::model_dir());
        let hotkey = cfg!(test)
            || unsafe {
                RegisterHotKey(
                    hwnd,
                    HOTKEY,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_SPACE as u32,
                ) != 0
            };
        let add = |id: usize, class: &str, txt: &str, style: u32, rect: RECT, font: HFONT| {
            let child = unsafe {
                CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(txt).as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    hwnd,
                    id as HMENU,
                    GetModuleHandleW(null()),
                    null(),
                )
            };
            send(child, WM_SETFONT, font as usize, 0);
            if class == "BUTTON" && style == BS_OWNERDRAW as u32 {
                motion::attach(child);
            }
            child
        };
        let button = |id, label, x, y, w, h| {
            add(
                id,
                "BUTTON",
                label,
                BS_OWNERDRAW as u32,
                s.rect(x, y, w, h),
                fonts.body,
            )
        };
        let initial = choices
            .iter()
            .position(|i| i.name == "English")
            .unwrap_or(0);
        button(DICTATE, "Dictation", 272, 25, 131, 38);
        button(MEETING, "Meeting", 407, 25, 129, 38);
        button(
            LANGUAGE,
            choices
                .get(initial)
                .map_or("No packs", |item| item.name.as_str()),
            582,
            22,
            169,
            44,
        );
        button(SETTINGS, "Settings", 766, 22, 44, 44);
        button(PAUSE, "Pause", 524, 128, 96, 48);
        button(RECORD, "Start", 634, 126, 172, 52);
        add(
            MIC,
            "BUTTON",
            "Include my mic",
            BS_AUTOCHECKBOX as u32,
            s.rect(473, 138, 153, 30),
            fonts.body,
        );
        button(IMPORT, "Import WAV", 457, 231, 144, 38);
        button(COPY, "Copy", 605, 231, 91, 38);
        button(SAVE, "Save", 700, 231, 85, 38);
        let draft = add(
            DRAFT,
            "EDIT",
            "",
            (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32 | WS_VSCROLL,
            s.rect(62, 293, 719, 208),
            fonts.edit,
        );
        send(draft, EM_SETLIMITTEXT, 4_000_000, 0);
        let words = add(
            WORDS,
            "EDIT",
            "",
            ES_AUTOHSCROLL as u32,
            s.rect(79, 299, 675, 25),
            fonts.body,
        );
        send(words, EM_SETLIMITTEXT, 800, 0);
        let auto = add(
            AUTO,
            "BUTTON",
            "Auto-update",
            BS_AUTOCHECKBOX as u32,
            s.rect(62, 421, 174, 30),
            fonts.body,
        );
        send(auto, BM_SETCHECK, updates::auto_enabled() as usize, 0);
        let startup = add(
            STARTUP,
            "BUTTON",
            "Start with Windows",
            BS_AUTOCHECKBOX as u32,
            s.rect(251, 421, 237, 30),
            fonts.body,
        );
        send(startup, BM_SETCHECK, tray::enabled() as usize, 0);
        button(CHECK, "Check for updates", 575, 421, 204, 46);
        button(ABOUT, "About", 710, 540, 96, 40);
        let overlay = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("ChimeKey"),
                WS_POPUP | SS_CENTER | SS_CENTERIMAGE,
                0,
                0,
                s.px(418),
                s.px(48),
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        send(overlay, WM_SETFONT, fonts.body as usize, 0);
        let status = if choices.is_empty() {
            "No language packs found. See README for setup."
        } else if !hotkey {
            "Shortcut in use. Click Start to dictate into ChimeKey."
        } else {
            "Ready. Speech stays on this device."
        };
        let app = Self {
            hwnd,
            overlay,
            scale: s,
            fonts,
            tray_ready: false,
            hotkey,
            meeting: false,
            settings: false,
            selected: initial,
            active: None,
            seconds: 0,
            status: status.into(),
            error: choices.is_empty(),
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
        unsafe { GetWindowTextLengthW(ctrl(self.hwnd, DRAFT)) > 0 }
    }
    fn show(&self, id: usize, visible: bool) {
        unsafe {
            ShowWindow(
                ctrl(self.hwnd, id),
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
    }

    fn languages(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            for (i, item) in self.choices.iter().enumerate() {
                let flags = if i == self.selected {
                    MF_CHECKED
                } else {
                    MF_STRING
                };
                AppendMenuW(menu, flags, i + 1, wide(&item.name).as_ptr());
            }
            let mut r = RECT::default();
            let control = ctrl(self.hwnd, LANGUAGE);
            GetWindowRect(control, &mut r);
            let selection = TrackPopupMenu(
                menu,
                TPM_RIGHTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                r.right,
                r.bottom,
                0,
                self.hwnd,
                null(),
            );
            DestroyMenu(menu);
            if selection > 0 && selection as usize <= self.choices.len() {
                self.select_language(selection as usize - 1);
            }
        }
    }

    fn select_language(&mut self, index: usize) {
        self.selected = index;
        let control = ctrl(self.hwnd, LANGUAGE);
        set_text(control, &self.choices[index].name);
        redraw(control);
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
        send(
            ctrl(self.hwnd, STARTUP),
            BM_SETCHECK,
            tray::enabled() as usize,
            0,
        );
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
            tray::notify(self.hwnd, NIM_MODIFY, self.tray_tip());
        }
        let busy = self.active.is_some();
        let available = !self.choices.is_empty();
        let home = !self.settings;
        self.show(DRAFT, home && self.has_text());
        for id in [WORDS, AUTO, STARTUP, CHECK] {
            self.show(id, !home);
        }
        for id in [RECORD, SAVE, COPY] {
            self.show(id, home);
        }
        self.show(IMPORT, home && !busy);
        self.show(PAUSE, home && self.meeting && busy);
        self.show(MIC, home && self.meeting && !busy);
        unsafe {
            SetWindowLongPtrW(
                ctrl(self.hwnd, SETTINGS),
                GWLP_USERDATA,
                self.settings as isize,
            );
        }
        redraw(ctrl(self.hwnd, SETTINGS));
        let updating = self.update_task.is_some();
        let enabled = |id, on: bool| unsafe {
            let child = ctrl(self.hwnd, id);
            EnableWindow(child, on as i32);
            redraw(child);
        };
        for (id, on) in [(DICTATE, !self.meeting), (MEETING, self.meeting)] {
            unsafe {
                SetWindowLongPtrW(ctrl(self.hwnd, id), GWLP_USERDATA, (on && home) as isize);
            }
            enabled(id, !busy);
        }
        enabled(IMPORT, available && !busy);
        enabled(SETTINGS, !busy);
        enabled(LANGUAGE, !busy && available);
        enabled(WORDS, !busy);
        enabled(
            PAUSE,
            busy && self.meeting && self.active.as_ref().is_some_and(|r| !r.control.stopped()),
        );
        enabled(
            RECORD,
            available && !self.active.as_ref().is_some_and(|r| r.control.stopped()),
        );
        enabled(CHECK, !busy && !updating && !self.installed);
        enabled(AUTO, !updating);
        enabled(ABOUT, !busy);
        enabled(COPY, !busy && self.has_text());
        enabled(SAVE, !busy && self.has_text());
        let paused = self.active.as_ref().is_some_and(|r| r.control.paused());
        set_text(
            ctrl(self.hwnd, PAUSE),
            if paused { "Resume" } else { "Pause" },
        );
        set_text(
            ctrl(self.hwnd, RECORD),
            if self.importing() {
                "Cancel import"
            } else if busy {
                "Stop"
            } else if self.meeting {
                "Start meeting"
            } else {
                "Start dictation"
            },
        );
        redraw(self.hwnd);
    }

    fn status(&mut self, text: &str, error: bool) {
        self.status = text.to_owned();
        self.error = error;
        redraw(self.hwnd);
    }

    fn show_overlay(&self, s: &str) {
        set_text(self.overlay, s);
        unsafe {
            let mut work = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
            SetWindowPos(
                self.overlay,
                HWND_TOPMOST,
                (work.right + work.left - self.scale.px(418)) / 2,
                work.bottom - self.scale.px(74),
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }

    fn start(&mut self, shortcut: bool) {
        if self.active.is_some() {
            return;
        }
        let index = self.selected;
        let Some(language) = self.choices.get(index).cloned() else {
            return;
        };
        let mode = if shortcut {
            self.settings = false;
            self.meeting = false;
            Mode::Dictation {
                target: Some(unsafe { GetForegroundWindow() } as usize),
            }
        } else if self.meeting {
            let mic = send(ctrl(self.hwnd, MIC), BM_GETCHECK, 0, 0) == 1;
            let message = if mic {
                "Start transcribing your microphone and all computer audio?\n\nOther apps and notifications can be heard. Muting in the call will not mute ChimeKey.\n\nChoose OK only if everyone has agreed."
            } else {
                "Start transcribing all computer audio?\n\nYour microphone will stay off. Other apps and notifications can be heard.\n\nChoose OK only if everyone has agreed."
            };
            if msg(
                self.hwnd,
                message,
                MB_OKCANCEL | MB_ICONINFORMATION | MB_DEFBUTTON2,
            ) != IDOK
            {
                return;
            }
            Mode::Meeting { mic }
        } else {
            Mode::Dictation { target: None }
        };
        self.begin(Recording::start(
            mode,
            language,
            window_text(ctrl(self.hwnd, WORDS)),
        ));
    }

    fn import_wav(&mut self) {
        use std::os::windows::ffi::OsStringExt;
        let Some(language) = self.choices.get(self.selected).cloned() else {
            return;
        };
        let mut name = vec![0u16; 32768];
        let filter = wide("WAV audio (*.wav)\0*.wav\0");
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as u32,
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
            ..Default::default()
        };
        if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
            return;
        }
        let path = std::ffi::OsString::from_wide(
            &name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())],
        );
        self.settings = false;
        self.meeting = false;
        self.begin(Recording::import(
            path.into(),
            language,
            window_text(ctrl(self.hwnd, WORDS)),
        ));
    }

    fn begin(&mut self, recording: Recording) {
        let shortcut = recording.mode.shortcut();
        self.original = window_text(ctrl(self.hwnd, DRAFT));
        set_text(ctrl(self.hwnd, DRAFT), "");
        self.seconds = 0;
        self.active = Some(recording);
        if shortcut {
            self.show_overlay("ChimeKey    •    Getting ready…");
        }
        unsafe {
            SetTimer(self.hwnd, LIVE, 25, None);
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
                self.show_overlay("ChimeKey    •    Finishing…");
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

    fn set_draft(&self, text: &str) {
        let draft = ctrl(self.hwnd, DRAFT);
        set_text(draft, text);
        self.show(DRAFT, !text.is_empty() && !self.settings);
        redraw(self.hwnd);
        send(draft, EM_SETSEL, i32::MAX as usize, -1);
        send(draft, EM_SCROLLCARET, 0, 0);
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
                        self.show_overlay(
                            "●   Listening    ·    Release Space to finish    ·    Esc cancels",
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
                    self.mic_level = mic;
                    self.output_level = output;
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
                        KillTimer(self.hwnd, LIVE);
                    }
                    self.mic_level = 0.;
                    self.output_level = 0.;
                    if cancelled || !self.has_text() {
                        self.set_draft(&self.original);
                    }
                    if cancelled {
                        self.status("Cancelled. Your previous transcript is unchanged.", false);
                    } else {
                        match outcome {
                            Ok(s) => self.status(&s, false),
                            Err(s) => self.status(&s, true),
                        }
                    }
                    self.original = String::new();
                    self.controls();
                    if via_key {
                        self.show_overlay(&self.status);
                        unsafe {
                            SetTimer(self.hwnd, HIDE, 2300, None);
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
        if self.active.is_some() {
            return;
        }
        let Some(task) = &self.update_task else {
            if !self.installed
                && Instant::now() >= self.next_check
                && send(ctrl(self.hwnd, AUTO), BM_GETCHECK, 0, 0) == 1
            {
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
                if self.automatic || msg(self.hwnd, &question, MB_YESNO | MB_ICONQUESTION) == IDYES
                {
                    self.update_task = Some(updates::start(Some(release)));
                    self.status("Downloading an update from GitHub…", false);
                } else {
                    self.status("Update postponed.", false);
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

    fn save(&mut self) {
        let draft = window_text(ctrl(self.hwnd, DRAFT));
        if draft.is_empty() {
            self.status("There’s no transcript to save yet.", false);
            return;
        }
        let mut name = vec![0u16; 32768];
        let file = wide(if self.meeting {
            "Meeting.txt"
        } else {
            "Dictation.txt"
        });
        name[..file.len()].copy_from_slice(&file);
        let filter = wide("Text documents (*.txt)\0*.txt\0");
        let mut dlg = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as u32,
            lpstrDefExt: w!("txt"),
            Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if unsafe { GetSaveFileNameW(&mut dlg) } != 0 {
            use std::os::windows::ffi::OsStringExt;
            let path = std::ffi::OsString::from_wide(
                &name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())],
            );
            match std::fs::write(path, draft) {
                Ok(()) => self.status("Saved a plain text file.", false),
                Err(e) => self.status(&format!("Could not save the transcript. {e}"), true),
            }
        }
    }

    fn action(&mut self, id: usize) {
        match id {
            SETTINGS if self.active.is_none() => {
                self.settings = !self.settings;
                self.controls();
            }
            LANGUAGE if self.active.is_none() => self.languages(),
            DICTATE | MEETING if self.active.is_none() => {
                self.settings = false;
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
                let edit = ctrl(self.hwnd, DRAFT);
                if unsafe { GetWindowTextLengthW(edit) } > 0 {
                    send(edit, EM_SETSEL, 0, -1);
                    send(edit, WM_COPY, 0, 0);
                    self.status("Transcript copied.", false);
                } else {
                    self.status("There’s no transcript to copy yet.", false);
                }
            }
            IMPORT if self.active.is_none() => self.import_wav(),
            SAVE => self.save(),
            CHECK => self.check(false),
            STARTUP => self.toggle_startup(send(ctrl(self.hwnd, STARTUP), BM_GETCHECK, 0, 0) == 1),
            AUTO => {
                let toggle = ctrl(self.hwnd, AUTO);
                let enabled = send(toggle, BM_GETCHECK, 0, 0) == 1;
                if updates::set_auto(enabled).is_ok() {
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
                    send(toggle, BM_SETCHECK, !enabled as usize, 0);
                    self.status("Could not save this preference.", true);
                }
            }
            ABOUT => {
                msg(
                    self.hwnd,
                    &format!(
                        "ChimeKey  {}   •   Windows preview\n\nTurn speech into text or take notes during a call. Use Import WAV for an existing recording.\n\nDictation\nClick Start dictation to write here. To type in another app, hold Ctrl + Alt + Space in a text box and release when done. If the field is unavailable, copy the draft here.\n\nMeeting\nAsk everyone before recording. Choose computer audio alone or include your microphone. Muting a call does not mute ChimeKey.\n\nSystem tray\nClose the window to keep your shortcut ready. Right-click the tray icon for quick actions, Start with Windows or Quit ChimeKey. Signing in never starts recording.\n\nPrivacy\nTinyASR uses your CPU. No GPU is required. Save or copy your draft before starting another session or quitting. Audio stays on your PC. Updates use GitHub.\n\ngithub.com/Shohruh04/ChimeKey",
                        updates::VERSION
                    ),
                    MB_OK | MB_ICONINFORMATION,
                );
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
            WM_PAINT => {
                paint::paint_window(hwnd);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_DRAWITEM if lp != 0 => {
                let info = &*(lp as *const DRAWITEMSTRUCT);
                if info.CtlType == ODT_BUTTON {
                    let s = Scale(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32);
                    paint::button(
                        info,
                        s,
                        GetWindowLongPtrW(info.hwndItem, GWLP_USERDATA) != 0,
                    );
                    return 1;
                }
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let dc = wp as HDC;
                let bg = if GetDlgCtrlID(lp as HWND) == MIC as i32 {
                    paint::PAGE
                } else {
                    0xffffff
                };
                SetBkColor(dc, bg);
                SetTextColor(dc, paint::INK);
                SetDCBrushColor(dc, bg);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => {
                let id = GetDlgCtrlID(wp as HWND) as usize;
                if matches!(
                    id,
                    DICTATE
                        | MEETING
                        | LANGUAGE
                        | RECORD
                        | SETTINGS
                        | ABOUT
                        | IMPORT
                        | COPY
                        | SAVE
                        | CHECK
                        | PAUSE
                ) && IsWindowEnabled(wp as HWND) != 0
                {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
                return DefWindowProcW(hwnd, message, wp, lp);
            }
            tray::CALLBACK if wp == 1 && lp as u32 == WM_RBUTTONUP => {
                tray::menu(hwnd);
                return 0;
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
                                tray::show(hwnd);
                            }
                        }
                        tray::SHOW => tray::show(hwnd),
                        tray::CALLBACK if wp == 1 && lp as u32 == WM_LBUTTONUP => tray::show(hwnd),
                        WM_SIZE
                            if wp == SIZE_MINIMIZED as usize
                                && app.tray_ready
                                && app.active.is_none() =>
                        {
                            ShowWindow(hwnd, SW_HIDE);
                        }
                        WM_COMMAND if wp >> 16 == BN_CLICKED as usize => app.action(wp & 0xffff),
                        WM_HOTKEY if wp == HOTKEY as usize && down(VK_SPACE) => app.start(true),
                        WM_TIMER if wp == LIVE => app.tick(),
                        WM_TIMER if wp == UPDATES => app.update_tick(),
                        WM_TIMER if wp == HIDE => {
                            KillTimer(hwnd, HIDE);
                            if !app.active.as_ref().is_some_and(|a| a.mode.shortcut()) {
                                ShowWindow(app.overlay, SW_HIDE);
                            }
                        }
                        WM_WTSSESSION_CHANGE if wp == WTS_SESSION_LOCK as usize => app.stop(true),
                        WM_POWERBROADCAST if wp == PBT_APMSUSPEND as usize => app.stop(true),
                        WM_CLOSE => {
                            if app.active.is_some() {
                                app.stop(false);
                                return true;
                            }
                            if app.tray_ready {
                                ShowWindow(hwnd, SW_HIDE);
                            } else {
                                DestroyWindow(hwnd);
                            }
                        }
                        _ => return false,
                    }
                    true
                });
                if handled {
                    return 0;
                }
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wp, lp)
    }
}

pub fn run() {
    let Some(_graphics) = shapes::Runtime::start() else {
        return;
    };
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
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
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let s = Scale(
            (GetDpiForSystem() as i32)
                .min((work.bottom - work.top - 90) * 96 / HEIGHT)
                .min((work.right - work.left - 40) * 96 / WIDTH)
                .max(72),
        );
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut bounds = s.rect(0, 0, WIDTH, HEIGHT);
        AdjustWindowRectEx(&mut bounds, style, 0, 0);
        let width = bounds.right - bounds.left;
        let height = bounds.bottom - bounds.top;
        let hwnd = CreateWindowExW(
            0,
            class,
            w!("ChimeKey"),
            style,
            (work.right + work.left - width) / 2,
            (work.bottom + work.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, s.0 as isize);
        let mut app = App::new(hwnd, s);
        app.tray_ready = tray::notify(hwnd, NIM_ADD, app.tray_tip());
        let visible = !background || !app.tray_ready;
        APP.with(|cell| cell.replace(Some(app)));
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        SetTimer(hwnd, UPDATES, 1000, None);
        if visible {
            tray::show(hwnd);
        }
        let mut event = MSG::default();
        while GetMessageW(&mut event, null_mut(), 0, 0) > 0 {
            if event.message == WM_KEYDOWN && event.wParam == VK_TAB as usize {
                motion::keyboard(true);
            }
            if IsDialogMessageW(hwnd, &event) == 0 {
                TranslateMessage(&event);
                DispatchMessageW(&event);
            }
        }
        if let Some(app) = APP.with(|cell| cell.take()) {
            DestroyWindow(app.overlay);
        }
    }
}
