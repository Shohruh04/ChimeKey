//! A GPUI popup that never takes focus from the dictation target.
use super::*;
use gpui::{
    App as Gui, Context, Entity, IntoElement, Render, Window, WindowKind, WindowOptions, prelude::*,
};
use kit::*;
use std::rc::Rc;
use windows_sys::Win32::Graphics::Gdi::*;

const W: i32 = 452;
const H: i32 = 64;
struct State {
    title: String,
    detail: String,
    error: bool,
    level: f32,
    start: Instant,
    leaving: bool,
}
thread_local! {static STATE:RefCell<Option<State>>=const{RefCell::new(None)};}
pub struct Pill(Motion);
pub fn options(cx: &mut Gui) -> WindowOptions {
    WindowOptions {
        kind: WindowKind::PopUp,
        titlebar: None,
        is_minimizable: false,
        is_movable: false,
        ..kit::options(cx, "ChimeKey indicator", W as f32, H as f32)
    }
}
pub fn create(win: &mut Window, cx: &mut Gui) -> Entity<Pill> {
    let hwnd = kit::hwnd(win);
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            (style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT) as i32,
        );
        SetWindowLongW(hwnd, GWL_STYLE, WS_POPUP as i32);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            W,
            H,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE,
        );
    }
    win.bounds_changed(cx);
    cx.new(|_| Pill(Motion::new()))
}
pub fn show(hwnd: HWND, headline: &str, detail: &str, error: bool) {
    if hwnd.is_null() {
        return;
    }
    STATE.with_borrow_mut(|s| {
        let start = s
            .as_ref()
            .filter(|s| !s.leaving)
            .map_or_else(Instant::now, |s| s.start);
        *s = Some(State {
            title: headline.into(),
            detail: detail.into(),
            error,
            level: 0.,
            start,
            leaving: false,
        });
    });
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let work = info.rcWork;
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96) as i32;
        let (w, h) = (W * dpi / 96, H * dpi / 96);
        let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h);
        if SetWindowRgn(hwnd, region, 0) == 0 {
            DeleteObject(region);
        }
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            (work.left + work.right - w) / 2,
            work.bottom - h - 20 * dpi / 96,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    redraw(hwnd);
}
pub fn level(hwnd: HWND, level: f32) {
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.level = level;
        }
    });
    if !hwnd.is_null() {
        redraw(hwnd);
    }
}
pub fn hide(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.leaving = true;
            s.start = Instant::now();
        }
    });
    redraw(hwnd);
    GUI.with_borrow(|ctx| {
        if let Some(cx) = ctx {
            cx.spawn(async move |cx| {
                if kit::animations() {
                    cx.background_executor()
                        .timer(Duration::from_millis(130))
                        .await;
                }
                if STATE.with_borrow(|s| s.as_ref().is_some_and(|p| p.leaving)) {
                    unsafe {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    STATE.take();
                }
            })
            .detach();
        }
    });
}
impl Render for Pill {
    fn render(&mut self, win: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let ui = Kit::new(win, &self.0, [W as f32, H as f32], Rc::new(|_, _, _| {}));
        STATE.with_borrow(|state| {
            let mut root = ui.root().bg(gpui::rgb(0x14233b));
            let Some(s) = state else { return root };
            let t = if self.0.enabled {
                (s.start.elapsed().as_secs_f32() / 0.13).min(1.)
            } else {
                1.
            };
            if t < 1. {
                win.request_animation_frame();
            }
            let alpha = if s.leaving { 1. - t } else { t };
            if s.error {
                root = root.child(ui.icon([16., 5., 46., 54.], "\u{e7ba}", RED));
            } else {
                root = root.child(ui.wave(
                    [18., 10., 45., 44.],
                    7,
                    0.54 + 0.46 * s.level.sqrt(),
                    0.5,
                    MINT,
                ));
            }
            root.child(
                ui.label(
                    [74., 6. + 4. * (1. - alpha), 360., 24.],
                    s.title.clone(),
                    15.,
                    if s.error { RED } else { INK },
                    BOLD,
                )
                .opacity(alpha),
            )
            .child(
                ui.label([74., 30., 360., 25.], s.detail.clone(), 13., MUTED, NORMAL)
                    .opacity(alpha),
            )
        })
    }
}
