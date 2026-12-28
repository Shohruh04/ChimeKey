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

pub(super) struct Guide {
    privacy: bool,
    code: isize,
    opened: Instant,
}

impl Guide {
    pub(super) fn new(privacy: bool, code: isize) -> Self {
        Self {
            privacy,
            code,
            opened: Instant::now(),
        }
    }
    pub(super) fn render(&self, page: Div, ui: &Kit, session: HWND) -> Div {
        let (title, icon, path, tip) = if self.privacy {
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
        let detail = if self.code == 5 {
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
                format!("Windows error {}", self.code),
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
