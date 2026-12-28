//! Windows file pickers and permission prompts dispatch paint messages while open.
//! Only hold a shared session borrow until a native operation returns.
use super::*;
use gpui::{Div, MouseButton, div, prelude::*, rgb, rgba};
use kit::*;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

type Finish = Box<dyn FnOnce(&mut App)>;
pub(super) type Native = Box<dyn FnOnce(&App) -> Finish>;

pub(super) fn run_pending() {
    APP.with(|cell| {
        let pending = cell
            .try_borrow_mut()
            .ok()
            .and_then(|mut state| state.as_mut()?.dialog.take());
        if let Some(show) = pending {
            let finish = {
                let state = cell.borrow();
                let Some(app) = state.as_ref() else { return };
                show(app)
            };
            if let Some(app) = cell.borrow_mut().as_mut() {
                finish(app);
                app.controls();
            }
        }
    });
}

impl App {
    pub(super) fn native<T: 'static>(
        &mut self,
        show: impl FnOnce(&App) -> T + 'static,
        finish: impl FnOnce(&mut App, T) + 'static,
    ) {
        self.dialog = Some(Box::new(move |app| {
            let result = show(app);
            Box::new(move |app| finish(app, result))
        }));
    }

    pub(super) fn import_wav(&mut self) {
        let Some(language) = self.choices.get(self.selected).cloned() else {
            return;
        };
        self.native(
            |app| choose_file(app, false),
            move |app, path| {
                if let Some(path) = path {
                    app.settings = false;
                    app.meeting = false;
                    app.begin(Recording::import(path, language, app.words.text()));
                }
            },
        );
    }

    pub(super) fn save(&mut self) {
        if !self.has_text() {
            self.status("There’s no transcript to save yet.", false);
            return;
        }
        self.native(
            |app| choose_file(app, true),
            |app, path| {
                if let Some(path) = path {
                    match std::fs::write(path, app.draft.replace('\n', "\r\n")) {
                        Ok(()) => app.status("Saved a plain text file.", false),
                        Err(e) => app.status(&format!("Could not save the transcript. {e}"), true),
                    }
                }
            },
        );
    }

    pub(super) fn open_settings(&mut self, privacy: bool) {
        self.native(
            move |app| unsafe {
                windows_sys::Win32::UI::Shell::ShellExecuteW(
                    app.hwnd,
                    w!("open"),
                    if privacy {
                        w!("ms-settings:privacy-microphone")
                    } else {
                        w!("ms-settings:sound")
                    },
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as isize
            },
            move |app, result| {
                if result <= 32 {
                    app.audio_guide = Some(Guide::new(privacy, result));
                }
            },
        );
    }
}

fn choose_file(app: &App, save: bool) -> Option<PathBuf> {
    let mut name = vec![0u16; 32768];
    let filter = if save {
        let file = wide(if app.meeting {
            "Meeting.txt"
        } else {
            "Dictation.txt"
        });
        name[..file.len()].copy_from_slice(&file);
        wide("Text documents (*.txt)\0*.txt\0")
    } else {
        wide("WAV audio (*.wav)\0*.wav\0")
    };
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: app.hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as u32,
        lpstrDefExt: if save { w!("txt") } else { null() },
        Flags: OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST | OFN_HIDEREADONLY
            },
        ..Default::default()
    };
    let accepted = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if accepted == 0 {
        return None;
    }
    let end = name.iter().position(|c| *c == 0)?;
    Some(std::ffi::OsString::from_wide(&name[..end]).into())
}

enum Page {
    Shortcut {
        privacy: bool,
        code: isize,
    },
    Help {
        mic: bool,
        copied: bool,
        test: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
        checked: bool,
    },
}
pub(super) struct Guide {
    page: Page,
    opened: Instant,
}

impl Guide {
    pub(super) fn new(privacy: bool, code: isize) -> Self {
        Self {
            page: Page::Shortcut { privacy, code },
            opened: Instant::now(),
        }
    }
    pub(super) fn render(&self, page: Div, ui: &Kit, app: &App) -> Div {
        let session = app.session;
        let Page::Shortcut { privacy, code } = self.page else {
            return self.render_help(page, ui, app);
        };
        let (title, icon, path, tip) = if privacy {
            (
                "Microphone privacy",
                "\u{e72e}",
                "Privacy & security  ›  Microphone",
                "Check microphone access for desktop apps, then try again.",
            )
        } else {
            (
                "Sound settings",
                "\u{e767}",
                "System  ›  Sound",
                "Test your input and output devices, then try again.",
            )
        };
        let t = if ui.motion.enabled {
            (self.opened.elapsed().as_secs_f32() / 0.16).min(1.)
        } else {
            1.
        };
        if t < 1. {
            ui.win.request_animation_frame();
        }
        let offset = (1. - t).powi(3);
        let dismiss = move || unsafe {
            PostMessageW(session, WM_COMMAND, CLOSE_GUIDE, 0);
        };
        let scrim = div()
            .absolute()
            .size_full()
            .occlude()
            .bg(rgba(0x0309129c))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                dismiss();
            });
        let detail = if code == 5 {
            "Windows denied this shortcut. Open Settings manually."
        } else {
            "Windows couldn’t open this shortcut. Open Settings manually."
        };
        let card = ui
            .panel([161., 163. + 9. * offset, 522., 276.])
            .occlude()
            .shadow_lg()
            .border_color(rgb(0x3a506b))
            .opacity(1. - offset * 0.28)
            .child(
                ui.area([26., 23., 42., 42.])
                    .rounded_full()
                    .bg(rgb(0x20423f)),
            )
            .child(ui.icon([26., 23., 42., 42.], icon, MINT))
            .child(ui.label([82., 21., 403., 46.], title, 22., INK, BOLD))
            .child(ui.label([27., 76., 471., 26.], detail, 14.5, MUTED, NORMAL))
            .child(
                ui.area([26., 114., 470., 47.])
                    .rounded(ui.p(10.))
                    .bg(rgb(TRACK)),
            )
            .child(
                ui.label([38., 123., 69., 29.], "Win + I", 14., MINT, BOLD)
                    .justify_center()
                    .bg(rgb(PAGE))
                    .rounded(ui.p(6.)),
            )
            .child(ui.label([124., 115., 360., 44.], path, 15., INK, BOLD))
            .child(ui.label([27., 170., 470., 28.], tip, 14.5, MUTED, NORMAL))
            .child(ui.label(
                [27., 211., 274., 42.],
                format!("Windows error {code}"),
                13.,
                MUTED,
                NORMAL,
            ))
            .child(ui.button(
                CLOSE_GUIDE,
                [374., 211., 122., 42.],
                "",
                "Got it",
                Style::Main,
                true,
            ));
        page.capture_key_down(move |event, _, cx| {
            cx.stop_propagation();
            if matches!(event.keystroke.key.as_str(), "escape" | "enter" | "space")
                && !event.is_held
            {
                dismiss();
            }
        })
        .child(scrim)
        .child(card)
    }
}

impl App {
    pub(super) fn guide_action(&mut self, id: usize) {
        if id == CLOSE_GUIDE {
            self.audio_guide = None;
            self.controls();
            return;
        }
        let Some(Guide {
            page: Page::Help {
                mic, copied, test, ..
            },
            ..
        }) = &mut self.audio_guide
        else {
            return;
        };
        match id {
            COPY_APP => {
                if let Ok(exe) = std::env::current_exe() {
                    copy_text(exe.to_string_lossy().into_owned());
                    *copied = true;
                }
            }
            PROBE if test.is_none() => {
                let mic = *mic;
                if mic && !self.check_microphone() {
                    self.audio_guide = None;
                    self.controls();
                    return;
                }
                let (tx, rx) = std::sync::mpsc::channel();
                if let Some(Guide {
                    page: Page::Help { test, .. },
                    ..
                }) = &mut self.audio_guide
                {
                    *test = Some(rx);
                }
                std::thread::spawn(move || {
                    let _ = tx.send(crate::capture::test_source(mic));
                });
            }
            _ => return,
        }
        self.controls();
    }

    pub(super) fn poll_guide(&mut self) {
        let Some(Guide {
            page: Page::Help {
                test, checked, mic, ..
            },
            ..
        }) = &mut self.audio_guide
        else {
            return;
        };
        let Some(rx) = test.as_ref() else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Device check stopped.".into()),
        };
        let mic = *mic;
        *test = None;
        *checked = true;
        match result {
            Ok(()) => {
                self.audio_guide = None;
                self.status(
                    if mic {
                        "Microphone ready. Start when you’re ready."
                    } else {
                        "Computer audio ready. Start your meeting when ready."
                    },
                    false,
                );
            }
            Err(e) => {
                let source = if mic { "Mic" } else { "Computer audio" };
                if e.starts_with(source) {
                    self.status(&e, true)
                } else {
                    self.status(&format!("{source} unavailable. {e}"), true)
                }
            }
        }
        self.controls();
    }

    #[cfg(all(test, feature = "preview"))]
    pub(super) fn preview_device_result(&mut self, result: Result<(), String>) {
        let Some(Guide {
            page: Page::Help { test, .. },
            ..
        }) = &mut self.audio_guide
        else {
            panic!("Audio help must be open");
        };
        let (tx, rx) = std::sync::mpsc::channel();
        *test = Some(rx);
        tx.send(result).unwrap();
        self.poll_guide();
    }
}

fn advice(mic: bool, status: &str) -> [&'static str; 3] {
    let input = if mic {
        "Press Win + I → System → Sound and test your default input."
    } else {
        "Press Win + I → System → Sound and test the default output."
    };
    let policy = "If Windows works, ask IT to review audio access for this copy of ChimeKey.";
    if status.contains("access denied") || status.contains("0x80070005") {
        if mic {
            return [
                "Open Settings → Privacy & security → Microphone.",
                "Check Microphone access and Let desktop apps access your microphone.",
                "If managed by your organization, ask IT to check the app’s audio rights.",
            ];
        }
        return [
            input,
            "Check whether your organization allows recording computer audio.",
            "Ask IT to review ChimeKey’s recording permissions, then reopen the app.",
        ];
    }
    if status.contains("0x8889000A") || status.contains("0x8889000a") {
        return [
            "Another app may be using the audio device exclusively.",
            "Finish other calls or recordings, then reconnect your device.",
            input,
        ];
    }
    if status.contains("0x88890010") || status.contains("Audio service:") {
        return [
            "Check that sound works in Windows.",
            "If Windows audio is unavailable, restart the PC and test again.",
            "If audio still fails, ask IT to check the Windows Audio service.",
        ];
    }
    if status.contains("Default device:") || status.contains("0x88890004") {
        return [
            "Connect your headset or audio device and select it as the default.",
            input,
            "Return here and check the device again.",
        ];
    }
    if status.contains("0x80070057") {
        return [
            input,
            "Using a portable or preview copy? Try the installed app from Start.",
            "If Windows works, use Copy app path and ask IT to check audio rights.",
        ];
    }
    [
        input,
        policy,
        "After a permission change, quit ChimeKey from its menu and reopen it.",
    ]
}

impl Guide {
    pub(super) fn help(mic: bool) -> Self {
        Self {
            page: Page::Help {
                mic,
                copied: false,
                test: None,
                checked: false,
            },
            opened: Instant::now(),
        }
    }
    fn render_help(&self, page: Div, ui: &Kit, app: &App) -> Div {
        let Page::Help {
            mic,
            copied,
            ref test,
            checked,
        } = self.page
        else {
            return page;
        };
        let session = app.session;
        let dismiss = move || unsafe {
            PostMessageW(session, WM_COMMAND, CLOSE_GUIDE, 0);
        };
        let backdrop = div()
            .absolute()
            .size_full()
            .occlude()
            .bg(rgba(0x0309129c))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                dismiss();
            });
        let source = if mic { "Microphone" } else { "Computer audio" };
        let code = app
            .status
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .find(|s| s.starts_with("0x") && s.len() == 10);
        let status = if test.is_some() {
            "Checking…"
        } else if checked {
            "Still unavailable"
        } else {
            "Audio help"
        };
        let subtitle = match code {
            Some(c) => format!("{status}   ·   {c}"),
            None => status.to_owned(),
        };
        let t = if ui.motion.enabled {
            (self.opened.elapsed().as_secs_f32() / 0.16).min(1.)
        } else {
            1.
        };
        if t < 1. {
            ui.win.request_animation_frame();
        }
        let mut card = ui
            .panel([108., 129. + 8. * (1. - t).powi(3), 628., 344.])
            .occlude()
            .shadow_lg()
            .border_color(rgb(0x3a506b))
            .child(ui.label([29., 18., 342., 36.], source, 23., INK, BOLD))
            .child(ui.label([30., 54., 450., 25.], subtitle, 14., MUTED, NORMAL))
            .child(
                ui.button(
                    CLOSE_GUIDE,
                    [558., 20., 42., 42.],
                    "\u{e711}",
                    "",
                    Style::Neutral,
                    true,
                )
                .aria_label("Close audio help"),
            );
        for (i, step) in advice(mic, &app.status).iter().enumerate() {
            let y = 97. + i as f32 * 43.;
            card = card
                .child(
                    ui.label([30., y, 27., 27.], (i + 1).to_string(), 13., MINT, BOLD)
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(0x20423f)),
                )
                .child(ui.label([71., y - 2., 531., 31.], *step, 14.5, INK, NORMAL));
        }
        card = card
            .child(ui.area([30., 230., 568., 1.]).bg(rgb(LINE)))
            .child(ui.label(
                [30., 239., 562., 28.],
                "This check opens the device without recording or saving audio.",
                13.5,
                MUTED,
                NORMAL,
            ))
            .child(ui.button(
                COPY_APP,
                [28., 278., 174., 43.],
                if copied { "\u{e73e}" } else { "\u{e8c8}" },
                if copied {
                    "Path copied"
                } else {
                    "Copy app path"
                },
                Style::Neutral,
                true,
            ))
            .child(ui.button(
                PROBE,
                [409., 278., 190., 43.],
                "\u{e72c}",
                if test.is_some() {
                    "Checking…"
                } else if mic {
                    "Test microphone"
                } else {
                    "Test output"
                },
                Style::Main,
                test.is_none(),
            ));
        page.capture_key_down(move |ev, _, cx| {
            if ev.keystroke.key == "escape" {
                cx.stop_propagation();
                dismiss();
            }
        })
        .child(backdrop)
        .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn troubleshooting_does_not_confuse_format_failures_with_permissions() {
        assert!(advice(true, "Mic access denied")[0].contains("Privacy"));
        assert!(advice(true, "Mic unavailable (0x80070057)")[0].contains("default input"));
        assert!(advice(true, "Mic unavailable (0x80070057)")[1].contains("installed app"));
        assert!(
            advice(false, "Computer audio unavailable (0x80070057)")[0].contains("default output")
        );
        assert!(advice(true, "0x8889000A")[0].contains("exclusively"));
        assert!(advice(true, "0x88890010")[2].contains("service"));
    }
}
