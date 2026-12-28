//! Shared GPUI controls for the tray app and the two setup modes.
use gpui::{
    AccessibleAction, App, Application, Bounds, Div, FontWeight, Image, ImageFormat, Pixels, Role,
    SharedString, Stateful, TitlebarOptions, Toggled, Window, WindowBounds, WindowOptions, div,
    img, prelude::*, px, rgb, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, collections::BTreeMap, ptr::null_mut, rc::Rc, sync::Arc, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
pub const PAGE: u32 = 0x0c1322;
pub const PANEL: u32 = 0x141f32;
pub const TRACK: u32 = 0x19283d;
pub const LINE: u32 = 0x2b3b53;
pub const INK: u32 = 0xf1f5fd;
pub const MUTED: u32 = 0xaabdd6;
pub const MINT: u32 = 0x72fac6;
pub const RED: u32 = 0xff9b9e;
pub const BOLD: FontWeight = FontWeight::SEMIBOLD;
pub const NORMAL: FontWeight = FontWeight::NORMAL;
pub type Rect = [f32; 4];
pub type Dispatch = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub fn application() -> Result<Application, String> {
    let platform = gpui_platform_windows::WindowsPlatform::new(false).map_err(|e| e.to_string())?;
    Ok(Application::with_platform(Rc::new(platform)))
}
pub fn hwnd(window: &Window) -> HWND {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(raw)) => raw.hwnd.get() as HWND,
        _ => null_mut(),
    }
}

pub fn options(cx: &App, title: &str, width: f32, height: f32) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..Default::default()
        }),
        show: false,
        focus: false,
        is_resizable: false,
        ..Default::default()
    }
}

pub fn place(hwnd: HWND, width: f32, height: f32) {
    unsafe {
        let on = 1i32;
        let caption = PAGE.swap_bytes() >> 8;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&on as *const i32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&caption as *const u32).cast(),
            4,
        );
        let mut work = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) == 0 {
            return;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        let factor = (dpi as f32 / 96.)
            .min((work.right - work.left - 36) as f32 / width)
            .min((work.bottom - work.top - 74) as f32 / height);
        let mut r = RECT {
            right: (width * factor).round() as i32,
            bottom: (height * factor).round() as i32,
            ..Default::default()
        };
        AdjustWindowRectExForDpi(
            &mut r,
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            0,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            dpi,
        );
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        SetWindowPos(
            hwnd,
            null_mut(),
            (work.right + work.left - w) / 2,
            (work.bottom + work.top - h) / 2,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

pub fn animations() -> bool {
    let mut enabled = 1i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        );
    }
    enabled != 0
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        ((x + (y - x) * t.clamp(0., 1.)).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

struct Tween {
    start: f32,
    end: f32,
    since: Instant,
}
impl Tween {
    fn sample(&self, now: Instant, duration: f32) -> f32 {
        let t = (now.saturating_duration_since(self.since).as_secs_f32() / duration).min(1.);
        self.start + (self.end - self.start) * (t * t * (3. - 2. * t))
    }
}

#[derive(Clone)]
pub struct Motion {
    pub enabled: bool,
    values: Rc<RefCell<BTreeMap<usize, Tween>>>,
    logo: Arc<Image>,
}

impl Motion {
    pub fn new() -> Self {
        Self {
            enabled: animations(),
            values: Default::default(),
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Ico,
                include_bytes!("../../assets/chimekey.ico").to_vec(),
            )),
        }
    }
    pub fn value(&self, id: usize, goal: f32, ms: f32, window: &Window) -> f32 {
        if !self.enabled {
            return goal;
        }
        let mut map = self.values.borrow_mut();
        let now = Instant::now();
        let entry = map.entry(id).or_insert(Tween {
            start: goal,
            end: goal,
            since: now,
        });
        let current = entry.sample(now, ms / 1000.);
        if entry.end != goal {
            *entry = Tween {
                start: current,
                end: goal,
                since: now,
            };
        }
        if (current - goal).abs() > 0.0001 {
            window.request_animation_frame();
        }
        current
    }
    fn hover(&self, id: usize, over: bool, window: &mut Window) {
        let mut map = self.values.borrow_mut();
        let now = Instant::now();
        let end = if over { 1. } else { 0. };
        let start = if self.enabled {
            map.get(&id).map_or(0., |v| v.sample(now, 0.15))
        } else {
            end
        };
        map.insert(
            id,
            Tween {
                start,
                end,
                since: now,
            },
        );
        window.refresh();
    }
    pub fn amount(&self, id: usize, window: &Window) -> f32 {
        let map = self.values.borrow();
        let Some(t) = map.get(&id) else { return 0. };
        let a = t.sample(Instant::now(), 0.15);
        if a != t.end {
            window.request_animation_frame();
        }
        a
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Main,
    Danger,
    Neutral,
    Quiet,
    Tab(bool),
}

pub struct Kit<'a> {
    pub win: &'a Window,
    pub motion: &'a Motion,
    scale: f32,
    dispatch: Dispatch,
}

impl<'a> Kit<'a> {
    pub fn new(win: &'a Window, motion: &'a Motion, design: [f32; 2], dispatch: Dispatch) -> Self {
        let viewport = win.viewport_size();
        let scale = (f32::from(viewport.width) / design[0])
            .min(f32::from(viewport.height) / design[1])
            .max(0.2);
        Self {
            win,
            motion,
            scale,
            dispatch,
        }
    }
    pub fn p(&self, n: f32) -> Pixels {
        px(n * self.scale)
    }
    pub fn root(&self) -> Div {
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(PAGE))
            .font_family("Segoe UI")
            .text_color(rgb(INK))
            .text_size(self.p(15.))
    }
    pub fn area(&self, [x, y, w, h]: Rect) -> Div {
        div()
            .absolute()
            .left(self.p(x))
            .top(self.p(y))
            .w(self.p(w))
            .h(self.p(h))
    }
    pub fn panel(&self, r: Rect) -> Div {
        self.area(r)
            .rounded(self.p(21.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(LINE))
    }
    pub fn label(
        &self,
        r: Rect,
        s: impl Into<SharedString>,
        n: f32,
        c: u32,
        weight: FontWeight,
    ) -> Div {
        self.area(r)
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_size(self.p(n))
            .line_height(self.p(n * 1.32))
            .font_weight(weight)
            .text_color(rgb(c))
            .child(s.into())
    }
    pub fn icon(&self, r: Rect, glyph: &'static str, c: u32) -> Div {
        self.label(r, glyph, 17., c, NORMAL)
            .justify_center()
            .font_family("Segoe Fluent Icons")
    }
    pub fn brand(&self, x: f32, y: f32) -> Div {
        self.area([x, y, 184., 46.])
            .flex()
            .items_center()
            .child(img(self.motion.logo.clone()).size(self.p(45.)))
            .child(
                div()
                    .ml(self.p(10.))
                    .text_size(self.p(24.))
                    .font_weight(FontWeight::BOLD)
                    .child("ChimeKey"),
            )
    }
    pub fn title(&self, y: f32, first: &'static str, second: &'static str, accent: u32) -> Div {
        self.area([36., y, 456., 62.])
            .flex()
            .items_center()
            .font_family("Georgia")
            .text_size(self.p(45.))
            .line_height(self.p(58.))
            .gap(self.p(10.))
            .child(first)
            .child(div().italic().text_color(rgb(accent)).child(second))
    }
    pub fn target(&self, item: Div, id: usize, name: &str, enabled: bool) -> Stateful<Div> {
        let item = item
            .id(("action", id))
            .role(Role::Button)
            .aria_label(name.to_owned());
        if !enabled {
            return item.opacity(0.54);
        }
        let click = self.dispatch.clone();
        let key = click.clone();
        let accessibility = click.clone();
        let motion = self.motion.clone();
        item.cursor_pointer()
            .focusable()
            .tab_stop(true)
            .tab_index(id as isize)
            .focus_visible(|s| s.border_color(rgb(MINT)))
            .active(|s| s.opacity(0.78))
            .on_hover(move |hover, w, _| motion.hover(id, *hover, w))
            .on_click(move |_, w, cx| click(id, w, cx))
            .on_key_down(move |event, w, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") && !event.is_held {
                    key(id, w, cx);
                    cx.stop_propagation();
                }
            })
            .on_a11y_action(AccessibleAction::Click, move |_, w, cx| {
                accessibility(id, w, cx)
            })
    }
    pub fn button(
        &self,
        id: usize,
        r: Rect,
        icon: &'static str,
        text: &str,
        style: Style,
        enabled: bool,
    ) -> Stateful<Div> {
        let t = if enabled {
            self.motion.amount(id, self.win)
        } else {
            0.
        };
        let (bg, over, fg) = match style {
            Style::Main => (MINT, 0xa1ffdc, 0x0c2821),
            Style::Danger => (RED, 0xffbaba, 0x341719),
            Style::Neutral => (TRACK, 0x273b52, INK),
            Style::Quiet => (PANEL, 0x243750, MUTED),
            Style::Tab(on) => (0, 0, if on { MINT } else { MUTED }),
        };
        let accent = if matches!(style, Style::Tab(_) | Style::Quiet) {
            mix(fg, MINT, t)
        } else {
            fg
        };
        let mut d = self
            .area(r)
            .flex()
            .items_center()
            .justify_center()
            .gap(self.p(9.))
            .rounded_full()
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(self.p(14.5))
            .text_color(rgb(accent))
            .whitespace_nowrap();
        if !matches!(style, Style::Tab(_)) {
            d = d.bg(rgb(mix(bg, over, t)));
        }
        if style == Style::Neutral {
            d = d.border_color(rgb(mix(LINE, 0x516b86, t)));
        }
        if !icon.is_empty() {
            d = d.child(
                div()
                    .font_family("Segoe Fluent Icons")
                    .text_size(self.p(16.))
                    .child(icon),
            );
        }
        if !text.is_empty() {
            d = d.child(
                div()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(matches!(style, Style::Main | Style::Danger), |d| {
                        d.font_weight(BOLD)
                    })
                    .child(text.to_owned()),
            );
        }
        self.target(
            d,
            id,
            if text.is_empty() { "Settings" } else { text },
            enabled,
        )
    }
    pub fn toggle(
        &self,
        id: usize,
        r: Rect,
        title: &str,
        checked: bool,
        enabled: bool,
    ) -> Stateful<Div> {
        let h = self.motion.amount(id, self.win);
        let t = self
            .motion
            .value(id + 10000, if checked { 1. } else { 0. }, 180., self.win);
        let track = div()
            .relative()
            .w(self.p(36.))
            .h(self.p(21.))
            .rounded_full()
            .bg(rgb(mix(mix(0x33445c, 0x546984, h), MINT, t)))
            .child(
                div()
                    .absolute()
                    .top(self.p(3.))
                    .left(self.p(3. + 15. * t))
                    .size(self.p(15.))
                    .rounded_full()
                    .bg(rgb(mix(INK, 0x0d312a, t))),
            );
        let d = self
            .area(r)
            .flex()
            .items_center()
            .gap(self.p(10.))
            .text_color(rgb(mix(INK, MINT, h)))
            .text_size(self.p(14.))
            .whitespace_nowrap()
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded(self.p(6.))
            .child(track)
            .child(title.to_owned());
        self.target(d, id, title, enabled)
            .role(Role::Switch)
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
    }
    pub fn wave(&self, r: Rect, count: usize, level: f32, phase: f32, accent: u32) -> Div {
        let spacing = r[2] / count as f32;
        let w = (spacing * 0.65).min(5.);
        let mut d = self.area(r);
        for n in 0..count {
            let x = n as f32 / (count - 1) as f32;
            let pulse = |c: f32, s: f32| (-((x - c) / s).powi(2)).exp();
            let envelope = (pulse(0.31, 0.088)
                + 0.47 * pulse(0.49, 0.084)
                + 0.79 * pulse(0.67, 0.104)
                + 0.22 * pulse(0.825, 0.045))
            .min(1.);
            let peak = (0.72 * (n as f32 * 1.18 + phase).sin()
                + 0.28 * (n as f32 * 0.38 - phase).cos())
            .abs();
            let height = w + (r[3] - w) * envelope * (0.34 + 0.66 * peak) * level.clamp(0., 1.);
            let color = mix(
                0x30455e,
                mix(accent, 0x7abaff, x * x),
                (envelope * 1.65).min(1.),
            );
            d = d.child(
                self.area([spacing * n as f32, (r[3] - height) / 2., w, height])
                    .bg(rgb(color))
                    .rounded_full(),
            );
        }
        d
    }
}

#[cfg(all(test, feature = "preview"))]
pub fn capture<V: Render + 'static>(
    view: gpui::WindowHandle<V>,
    cx: &mut gpui::AsyncApp,
    file: &str,
) {
    let handle: gpui::AnyWindowHandle = view.into();
    handle
        .update(cx, |_, w, cx| {
            w.bounds_changed(cx);
            w.draw(cx).clear(cx);
            let img = w.render_to_image().expect("render GPUI scene");
            assert!(
                img.pixels().any(|p| p[0] < 40 && p[1] < 60 && p[2] < 80),
                "No dark frame drawn"
            );
            assert!(
                img.pixels().any(|p| p[1] > 200 && p[0] < 180 && p[2] > 120),
                "No mint on frame"
            );
            let mut out = png::Encoder::new(
                std::fs::File::create(file).unwrap(),
                img.width(),
                img.height(),
            );
            out.set_color(png::ColorType::Rgba);
            out.set_depth(png::BitDepth::Eight);
            out.write_header()
                .unwrap()
                .write_image_data(img.as_raw())
                .unwrap();
        })
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transition_finishes_and_reverses_without_a_jump() {
        use std::time::Duration;
        let start = Instant::now();
        let fade = Tween {
            since: start,
            start: 0.,
            end: 1.,
        };
        let mid = start + Duration::from_millis(75);
        let reverse = Tween {
            since: mid,
            start: fade.sample(mid, 0.15),
            end: 0.,
        };
        assert_eq!(reverse.sample(mid, 0.15), 0.5);
        assert_eq!(reverse.sample(mid + Duration::from_secs(1), 0.15), 0.);
        assert_eq!(fade.sample(start + Duration::from_secs(1), 0.15), 1.);
    }
}
