//! The language picker lives in the GPUI scene. A modal Win32 menu would
//! pump paint messages while the session state is still mutably borrowed.
use super::*;
use gpui::{Div, MouseButton, Role, ScrollHandle, div, prelude::*, rgb};
use kit::*;

const SCRIPTS: [(&str, &str); 3] = [
    ("uz-Latn", "Latin"),
    ("uz-Cyrl", "Cyrillic"),
    ("uz-Latin-Russian", "Mixed"),
];
pub(super) const UZBEK_ROW: usize = 120;
const ROW: f32 = 40.;
const MENU_WIDTH: f32 = 230.;

pub(super) struct Menu {
    cursor: usize,
    scroll: ScrollHandle,
    opened: Instant,
}

fn script(choices: &[Language], index: usize) -> Option<usize> {
    let code = &choices.get(index)?.code;
    SCRIPTS.iter().position(|(key, _)| key == code)
}

// Script buttons share one row below Uzbek, even when a user adds more packs.
fn menu_row(choices: &[Language], index: usize) -> usize {
    let mut row = 0;
    for (i, item) in choices.iter().enumerate() {
        if script(choices, i).is_some() {
            if script(choices, index).is_some() {
                return row + 1;
            }
            if item.code == SCRIPTS[0].0 {
                row += 2;
            }
        } else if i == index {
            return row;
        } else {
            row += 1;
        }
    }
    row
}

impl App {
    pub(super) fn select_uzbek(&mut self) {
        if script(&self.choices, self.selected).is_some() {
            self.dismiss_languages();
        } else if let Some(index) = self.choices.iter().position(|l| l.code == SCRIPTS[0].0) {
            self.select_language(index);
        }
    }

    pub(super) fn toggle_languages(&mut self) {
        if self.language_menu.is_some() {
            self.dismiss_languages();
        } else if !self.choices.is_empty() {
            let menu = Menu {
                cursor: self.selected,
                scroll: ScrollHandle::new(),
                opened: Instant::now(),
            };
            menu.scroll
                .scroll_to_item(menu_row(&self.choices, self.selected));
            self.language_menu = Some(menu);
            self.controls();
        }
    }

    pub(super) fn dismiss_languages(&mut self) {
        if self.language_menu.take().is_some() {
            self.controls();
        }
    }

    pub(super) fn language_key(&mut self, key: &str) {
        let Some(menu) = &mut self.language_menu else {
            return;
        };
        let count = self.choices.len();
        let cursor = menu.cursor;
        match key {
            "escape" | "tab" => self.dismiss_languages(),
            "enter" | "space" => self.select_language(cursor),
            "up" | "down" | "home" | "end" | "left" | "right" => {
                let next = match key {
                    "home" => 0,
                    "end" => count - 1,
                    "up" => (cursor + count - 1) % count,
                    "down" => (cursor + 1) % count,
                    _ => {
                        let Some(i) = script(&self.choices, cursor) else {
                            return;
                        };
                        let offset = if key == "left" { 2 } else { 1 };
                        let code = SCRIPTS[(i + offset) % 3].0;
                        self.choices
                            .iter()
                            .position(|l| l.code == code)
                            .unwrap_or(cursor)
                    }
                };
                menu.cursor = next;
                menu.scroll.scroll_to_item(menu_row(&self.choices, next));
                redraw(self.hwnd);
            }
            _ => {}
        }
    }
}

impl Menu {
    pub(super) fn render(&self, page: Div, ui: &Kit, app: &App) -> Div {
        let elapsed = self.opened.elapsed().as_secs_f32();
        let t = if ui.motion.enabled {
            (elapsed / 0.14).min(1.)
        } else {
            1.
        };
        let ease = 1. - (1. - t).powi(3);
        if t < 1. {
            ui.win.request_animation_frame();
        }
        let session = app.session;
        let backdrop = div().absolute().size_full().occlude().on_mouse_down(
            MouseButton::Left,
            move |_, _, cx| {
                cx.stop_propagation();
                unsafe {
                    PostMessageW(session, WM_COMMAND, DISMISS_LANGUAGE, 0);
                }
            },
        );
        let mut list = div()
            .id("speech-languages")
            .role(Role::ListBox)
            .aria_label("Speech language")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let mut rows = 0;
        for (i, lang) in app.choices.iter().enumerate() {
            let is_uzbek = script(&app.choices, i).is_some();
            if is_uzbek && lang.code != SCRIPTS[0].0 {
                continue;
            }
            let selected = if is_uzbek {
                script(&app.choices, app.selected).is_some()
            } else {
                i == app.selected
            };
            let focused = if is_uzbek {
                script(&app.choices, self.cursor).is_some()
            } else {
                self.cursor == i
            };
            let label = if is_uzbek { "Uzbek" } else { &lang.name };
            let id = if is_uzbek {
                UZBEK_ROW
            } else {
                FIRST_LANGUAGE + i
            };
            let hover = ui.motion.amount(id, ui.win);
            let row = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .w_full()
                .h(ui.p(ROW))
                .px(ui.p(12.))
                .rounded(ui.p(10.))
                .border_1()
                .border_color(if focused && self.cursor != app.selected {
                    rgb(MINT)
                } else {
                    gpui::transparent_black().into()
                })
                .bg(rgb(mix(
                    if selected { 0x203e47 } else { TRACK },
                    if selected { 0x285455 } else { 0x293e57 },
                    hover,
                )))
                .text_color(rgb(if selected { MINT } else { INK }))
                .text_size(ui.p(14.5))
                .child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(label.to_owned()),
                )
                .when(selected, |d| {
                    d.child(
                        div()
                            .font_family("Segoe Fluent Icons")
                            .text_size(ui.p(15.))
                            .child("\u{e73e}"),
                    )
                });
            list = list.child(
                ui.target(row, id, label, true)
                    .tab_stop(false)
                    .role(Role::ListBoxOption)
                    .aria_selected(selected),
            );
            rows += 1;
            if is_uzbek {
                let mut scripts = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .w_full()
                    .h(ui.p(ROW))
                    .gap(ui.p(4.));
                for (code, title) in SCRIPTS {
                    let Some(index) = app.choices.iter().position(|l| l.code == code) else {
                        continue;
                    };
                    let active = index == app.selected;
                    let id = FIRST_LANGUAGE + index;
                    let hover = ui.motion.amount(id, ui.win);
                    let chip = div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .h(ui.p(30.))
                        .rounded(ui.p(8.))
                        .border_1()
                        .border_color(rgb(if index == self.cursor { MINT } else { LINE }))
                        .bg(rgb(mix(
                            if active { 0x244842 } else { PANEL },
                            0x2d455d,
                            hover,
                        )))
                        .text_color(rgb(if active { MINT } else { INK }))
                        .text_size(ui.p(12.5))
                        .child(title);
                    scripts = scripts.child(
                        ui.target(chip, id, &format!("Uzbek ({title})"), true)
                            .tab_stop(false)
                            .role(Role::ListBoxOption)
                            .aria_selected(active),
                    );
                }
                list = list.child(scripts);
                rows += 1;
            }
        }
        let panel = ui
            .area([
                749. - MENU_WIDTH,
                73. - 5. * (1. - ease),
                MENU_WIDTH,
                rows.min(9) as f32 * ROW + 16.,
            ])
            .occlude()
            .shadow_lg()
            .rounded(ui.p(16.))
            .border_1()
            .border_color(rgb(0x3a506b))
            .bg(rgb(TRACK))
            .p(ui.p(7.))
            .opacity(0.78 + 0.22 * ease)
            .child(list);
        page.capture_key_down(|event, _, cx| {
            let key = event.keystroke.key.as_str();
            if matches!(
                key,
                "up" | "down"
                    | "left"
                    | "right"
                    | "escape"
                    | "enter"
                    | "space"
                    | "tab"
                    | "home"
                    | "end"
            ) {
                if key != "tab" {
                    cx.stop_propagation();
                }
                APP.with(|cell| {
                    if let Ok(mut state) = cell.try_borrow_mut()
                        && let Some(app) = state.as_mut()
                    {
                        app.language_key(key);
                    }
                });
            }
        })
        .child(backdrop)
        .child(panel)
    }
}
