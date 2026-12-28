//! The view only reads session state and posts commands back to the controller.
use super::kit::*;
use super::*;
use gpui::{Context, Div, FontWeight, Render, Window, prelude::*, rgb};
use std::rc::Rc;

pub struct Screen {
    motion: Motion,
    opened: Instant,
}
impl Screen {
    pub fn new() -> Self {
        Self {
            motion: Motion::new(),
            opened: Instant::now(),
        }
    }
    fn page(&self, app: &App, win: &Window) -> Div {
        let session = app.session;
        let ui = Kit::new(
            win,
            &self.motion,
            [WIDTH as f32, HEIGHT as f32],
            Rc::new(move |id, _, _| unsafe {
                PostMessageW(session, WM_COMMAND, id, 0);
            }),
        );
        let idle = app.active.is_none() && !app.awaiting_permission;
        let home = !app.settings && !app.about;
        let language = app
            .choices
            .get(app.selected)
            .map_or("No packs", |p| p.name.as_str());
        let expanded = app.language_menu.is_some();
        let slide = self
            .motion
            .value(1, if app.meeting { 1. } else { 0. }, 220., win);
        let selection = self.motion.value(2, if home { 1. } else { 0. }, 145., win);
        let mut page = ui
            .root()
            .child(ui.brand(36., 21.))
            .child(
                ui.area([268., 21., 272., 46.])
                    .bg(rgb(TRACK))
                    .rounded_full(),
            )
            .child(
                ui.area([272. + slide * 133., 25., 131., 38.])
                    .bg(rgb(0x26434e))
                    .rounded_full()
                    .opacity(selection),
            )
            .child(ui.button(
                DICTATE,
                [272., 25., 131., 38.],
                "\u{e720}",
                "Dictation",
                Style::Tab(home && !app.meeting),
                idle,
            ))
            .child(ui.button(
                MEETING,
                [405., 25., 131., 38.],
                "\u{e716}",
                "Meeting",
                Style::Tab(home && app.meeting),
                idle,
            ))
            .child(
                ui.button(
                    LANGUAGE,
                    [579., 22., 170., 44.],
                    "\u{e774}",
                    language,
                    Style::Neutral,
                    idle && !app.choices.is_empty(),
                )
                .pr(ui.p(14.))
                .aria_expanded(expanded)
                .when(expanded, |d| d.bg(rgb(0x203749)).border_color(rgb(MINT))),
            )
            .child(
                ui.icon(
                    [717., 25., 21., 38.],
                    if expanded { "\u{e70e}" } else { "\u{e70d}" },
                    if expanded { MINT } else { MUTED },
                )
                .text_size(ui.p(12.)),
            )
            .child(
                ui.button(
                    SETTINGS,
                    [764., 22., 44., 44.],
                    "\u{e713}",
                    "",
                    Style::Neutral,
                    idle,
                )
                .when(app.settings && !app.about, |d| {
                    d.bg(rgb(0x294554)).text_color(rgb(MINT))
                }),
            )
            .child(ui.area([36., 87., 772., 1.]).bg(rgb(LINE)))
            .child(ui.panel([36., 210., 772., 314.]));
        page = if app.about {
            about(page, &ui)
        } else if app.settings {
            settings(page, &ui, app)
        } else {
            self.workspace(page, &ui, app)
        };
        let sound = home && app.sound_error.is_some() && idle;
        let status = if sound && app.status.contains("0x80070057") {
            "Device unavailable"
        } else if sound && app.status.starts_with("Mic access denied") {
            "Microphone access is off."
        } else {
            &app.status
        };
        let microphone = sound && app.sound_error == Some(true);
        page = page
            .child(ui.icon(
                [36., 540., 24., 40.],
                if app.error { "\u{e7ba}" } else { "\u{e72e}" },
                if app.error { RED } else { MINT },
            ))
            .child(
                ui.label(
                    [
                        if sound { 210. } else { 68. },
                        540.,
                        if microphone {
                            170.
                        } else if sound {
                            310.
                        } else {
                            624.
                        },
                        40.,
                    ],
                    status.to_owned(),
                    14.,
                    if app.error { RED } else { MUTED },
                    NORMAL,
                )
                .overflow_hidden()
                .text_ellipsis(),
            )
            .child(ui.button(
                if !app.tray_ready && !app.about {
                    TRAY_MENU
                } else {
                    ABOUT
                },
                [707., 540., 101., 40.],
                if !app.tray_ready && !app.about {
                    "\u{e700}"
                } else {
                    "\u{e946}"
                },
                if app.about {
                    "Back"
                } else if !app.tray_ready {
                    "Menu"
                } else {
                    "About"
                },
                Style::Tab(app.about),
                idle,
            ));
        if sound {
            page = page
                .child(ui.button(
                    AUDIO_HELP,
                    [68., 540., 132., 40.],
                    "\u{e946}",
                    "Audio help",
                    Style::Neutral,
                    true,
                ))
                .child(ui.button(
                    SOUND,
                    [536., 540., 164., 40.],
                    "\u{e767}",
                    "Sound settings",
                    Style::Neutral,
                    true,
                ));
        }
        if microphone {
            page = page.child(ui.button(
                PRIVACY,
                [387., 540., 142., 40.],
                "\u{e72e}",
                "Mic privacy",
                Style::Neutral,
                true,
            ));
        }
        if let Some(guide) = &app.audio_guide {
            page = guide.render(page, &ui, app);
        } else if let Some(menu) = &app.language_menu {
            page = menu.render(page, &ui, app);
        }
        page
    }
    fn workspace(&self, mut page: Div, ui: &Kit, app: &App) -> Div {
        let idle = app.active.is_none();
        let can_start = !app.choices.is_empty() && !app.awaiting_permission;
        let stopped = app.active.as_ref().is_some_and(|r| r.control.stopped());
        let paused = app.active.as_ref().is_some_and(|r| r.control.paused());
        let importing = app.importing();
        let (action, glyph) = if app.awaiting_permission {
            ("Waiting…", "\u{e72e}")
        } else if importing {
            ("Cancel import", "\u{e71a}")
        } else if !idle {
            ("Stop", "\u{e71a}")
        } else if app.sound_error.is_some() {
            ("Try again", "\u{e72c}")
        } else if app.meeting {
            ("Start meeting", "\u{e768}")
        } else {
            ("Start dictation", "\u{e720}")
        };
        let hover = self.motion.amount(RECORD, ui.win);
        page = page.child(ui.button(
            RECORD,
            [634., 126., 174., 52.],
            glyph,
            action,
            if idle { Style::Main } else { Style::Danger },
            can_start && !stopped,
        ));
        if app.meeting {
            page = page
                .child(ui.title(97., "Meeting", "notes", MINT))
                .child(ui.label(
                    [38., 158., 454., 35.],
                    "Capture computer audio with everyone’s permission.",
                    14.,
                    MUTED,
                    NORMAL,
                ));
            if idle {
                page = page.child(ui.toggle(
                    MIC,
                    [453., 132., 174., 40.],
                    "Include my mic",
                    app.include_mic,
                    true,
                ));
            } else {
                page = page.child(ui.button(
                    PAUSE,
                    [503., 128., 116., 48.],
                    if paused { "\u{e768}" } else { "\u{e769}" },
                    if paused { "Resume" } else { "Pause" },
                    Style::Neutral,
                    !stopped,
                ));
            }
        } else {
            page = page.child(ui.title(97., "Voice", "typing", MINT));
            if app.hotkey {
                page = page
                    .child(ui.label([38., 158., 45., 35.], "Hold", 14., MUTED, NORMAL))
                    .child(ui.label(
                        [254., 158., 340., 35.],
                        "to dictate into a text field.",
                        14.,
                        MUTED,
                        NORMAL,
                    ));
                for (x, w, title) in [(81., 44., "Ctrl"), (132., 40., "Alt"), (179., 64., "Space")]
                {
                    page = page.child(
                        ui.label([x, 162., w, 26.], title, 13., INK, NORMAL)
                            .justify_center()
                            .bg(rgb(PANEL))
                            .border_1()
                            .border_color(rgb(LINE))
                            .rounded(ui.p(6.)),
                    );
                }
            } else {
                page = page.child(ui.label(
                    [38., 158., 520., 35.],
                    "Click Start dictation to write here.",
                    14.,
                    MUTED,
                    NORMAL,
                ));
            }
        }
        let can_export = idle && app.has_text();
        page = page
            .child(ui.label([60., 225., 112., 43.], "Transcript", 16., INK, BOLD))
            .child(ui.label(
                [172., 225., 96., 43.],
                timestamp(app.seconds),
                14.,
                MUTED,
                NORMAL,
            ))
            .child(ui.button(
                COPY,
                [601., 227., 92., 40.],
                "\u{e8c8}",
                "Copy",
                Style::Quiet,
                can_export,
            ))
            .child(ui.button(
                SAVE,
                [696., 227., 91., 40.],
                "\u{e74e}",
                "Save",
                Style::Quiet,
                can_export,
            ))
            .child(ui.area([60., 280., 724., 1.]).bg(rgb(LINE)));
        if idle {
            page = page.child(ui.button(
                IMPORT,
                [452., 227., 145., 40.],
                "\u{e8e5}",
                "Import WAV",
                Style::Quiet,
                can_start,
            ));
        }
        if app.has_text() {
            let text = ui
                .area([61., 299., 722., 201.])
                .id("draft")
                .overflow_y_scroll()
                .track_scroll(&app.scroll)
                .text_size(ui.p(17.))
                .line_height(ui.p(26.))
                .child(app.draft.clone());
            return page.child(text);
        }
        let (title, detail) = if let Some(mic) = app.sound_error {
            page = page
                .child(
                    ui.area([389., 321., 66., 66.])
                        .rounded_full()
                        .bg(rgb(0x412936)),
                )
                .child(
                    ui.icon(
                        [389., 321., 66., 66.],
                        if mic { "\u{ec54}" } else { "\u{e74f}" },
                        RED,
                    )
                    .text_size(ui.p(22.)),
                );
            if app.status.contains("0x80070057") {
                page = page.child(
                    ui.label(
                        [50., 473., 744., 26.],
                        "Audio help shows the next steps and can check your device without recording.",
                        13.,
                        MUTED,
                        NORMAL,
                    )
                    .justify_center(),
                );
            }
            if mic && app.status.starts_with("Mic access denied") {
                (
                    "Microphone access is off",
                    "Open Mic privacy and allow desktop apps to use your microphone.",
                )
            } else if mic {
                (
                    "Microphone unavailable",
                    "Test the default input in Windows Settings → System → Sound.",
                )
            } else {
                (
                    "Computer audio unavailable",
                    "Check the default output in Sound settings, then try again.",
                )
            }
        } else {
            let level = app.mic_level.max(app.output_level).clamp(0., 1.);
            let energy = if idle {
                0.87 + 0.13 * hover
            } else if paused {
                0.08
            } else if importing || stopped {
                0.58
            } else {
                0.13 + 0.87 * level.sqrt()
            };
            let moving = !idle && !paused && self.motion.enabled;
            let phase = if moving {
                ui.win.request_animation_frame();
                self.opened.elapsed().as_secs_f32() * 3.6
            } else {
                0.
            };
            page = page.child(ui.wave([156., 315., 534., 79.], 89, energy, phase, MINT));
            if app.awaiting_permission {
                (
                    "Allow microphone access",
                    "Answer the Windows prompt to continue.",
                )
            } else if !can_start {
                (
                    "Choose a language pack",
                    "Open Setup and install an offline speech pack.",
                )
            } else if importing {
                (
                    "Transcribing audio",
                    "You can cancel this import at any time.",
                )
            } else if stopped {
                (
                    "Finishing your transcript",
                    "Processing the last words on this device.",
                )
            } else if paused {
                ("Paused", "Resume to keep transcribing.")
            } else if !idle && app.status.starts_with("Getting") {
                (
                    "Getting ready",
                    "Wait for the listening indicator before speaking.",
                )
            } else if !idle {
                ("Listening", "Press Esc to cancel.")
            } else if app.meeting {
                (
                    "Ready for your call",
                    "Start a meeting to see a transcript with timestamps.",
                )
            } else {
                (
                    "Ready when you are",
                    "Start dictation and speak into your microphone.",
                )
            }
        };
        page.child(
            ui.label([50., 403., 744., 37.], title, 23., INK, FontWeight::BOLD)
                .justify_center(),
        )
        .child(
            ui.label([50., 442., 744., 30.], detail, 15., MUTED, NORMAL)
                .justify_center(),
        )
    }
}

fn settings(page: Div, ui: &Kit, app: &App) -> Div {
    let available = app.update_task.is_none();
    page.child(ui.title(97., "Your", "settings", MINT))
        .child(ui.label(
            [38., 158., 675., 35.],
            "Choose Dictation or Meeting above to return to your transcript.",
            14.,
            MUTED,
            NORMAL,
        ))
        .child(ui.label([62., 228., 610., 30.], "Vocabulary", 16., INK, BOLD))
        .child(ui.label(
            [62., 258., 710., 26.],
            "Separate names or technical terms with commas. This list lasts until you quit.",
            14.,
            MUTED,
            NORMAL,
        ))
        .child(
            ui.area([62., 287., 720., 47.])
                .rounded(ui.p(10.))
                .border_1()
                .border_color(rgb(0x405570)),
        )
        .child(ui.area([62., 356., 720., 1.]).bg(rgb(LINE)))
        .child(ui.label(
            [62., 370., 340., 33.],
            format!("ChimeKey    v{}", updates::VERSION),
            15.,
            INK,
            BOLD,
        ))
        .child(ui.toggle(
            AUTO,
            [62., 414., 170., 43.],
            "Auto-update",
            app.auto,
            available,
        ))
        .child(ui.toggle(
            STARTUP,
            [248., 414., 240., 43.],
            "Start with Windows",
            app.startup,
            true,
        ))
        .child(ui.button(
            CHECK,
            [573., 411., 207., 48.],
            "",
            if available {
                "Check for updates"
            } else {
                "Checking…"
            },
            Style::Neutral,
            available && !app.installed,
        ))
        .child(ui.label(
            [62., 463., 680., 33.],
            "Startup opens the tray icon. Recording stays off.",
            14.,
            MUTED,
            NORMAL,
        ))
}

fn about(mut page: Div, ui: &Kit) -> Div {
    page = page
        .child(ui.title(97., "About", "ChimeKey", MINT))
        .child(ui.label(
            [38., 158., 690., 35.],
            format!(
                "Windows x64  ·  v{}  ·  Rust, GPUI and TinyASR",
                updates::VERSION
            ),
            14.,
            MUTED,
            NORMAL,
        ));
    for (i, (topic, detail)) in [
        (
            "Dictation",
            "Hold Ctrl + Alt + Space in a text field. Speak after Listening appears, then release.",
        ),
        (
            "Meeting",
            "Ask everyone first. Computer audio includes other apps and notifications.",
        ),
        (
            "Your privacy",
            "Speech stays on this PC. Copy or save your draft before you quit.",
        ),
        (
            "System tray",
            "Close the idle window to keep the shortcut. Right-click the icon to quit.",
        ),
        (
            "Updates",
            "Check for updates in Settings. Updates come from GitHub.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 227. + i as f32 * 56.;
        page = page
            .child(ui.label([60., y, 130., 38.], topic, 14., INK, BOLD))
            .child(ui.label([190., y, 596., 38.], detail, 14., MUTED, NORMAL));
        if i < 4 {
            page = page.child(ui.area([60., y + 46., 722., 1.]).bg(rgb(LINE)));
        }
    }
    page
}

impl Render for Screen {
    fn render(&mut self, win: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        APP.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|state| state.as_ref().map(|app| self.page(app, win)))
                .unwrap_or_else(|| gpui::div().size_full().bg(rgb(PAGE)))
        })
    }
}
#[cfg(all(test, feature = "preview"))]
mod preview;
