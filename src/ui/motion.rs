//! Lightweight hover transitions for owner-drawn Win32 buttons.
//! Only a moving button owns a timer. The OS reduced-motion setting wins.
use super::*;
use std::collections::HashMap;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
const TICK: usize = 0x4c01;

struct Fade {
    start: f32,
    end: f32,
    since: Instant,
}
impl Fade {
    fn value(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.since).as_secs_f32() / 0.15).min(1.);
        self.start + (self.end - self.start) * (t * t * (3. - 2. * t))
    }
}
thread_local! {
    static FADES: RefCell<HashMap<HWND,Fade>>=RefCell::new(HashMap::new());
    static KEYBOARD:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}

pub fn keyboard(show: bool) {
    KEYBOARD.set(show);
}
pub fn focus_visible() -> bool {
    KEYBOARD.get()
}
pub fn amount(hwnd: HWND) -> f32 {
    FADES.with_borrow(|map| map.get(&hwnd).map_or(0., |f| f.value(Instant::now())))
}
pub fn attach(hwnd: HWND) {
    unsafe {
        SetWindowSubclass(hwnd, Some(subclass), TICK, 0);
    }
}

fn transition(hwnd: HWND, over: bool) {
    let end = if over { 1.0 } else { 0.0 };
    if FADES.with_borrow(|map| map.get(&hwnd).is_some_and(|f| f.end == end)) {
        return;
    }
    unsafe {
        if over {
            let mut event = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut event);
        }
        let mut motion = 1i32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut motion as *mut i32).cast(),
            0,
        );
        let start = if motion == 0 { end } else { amount(hwnd) };
        FADES.with_borrow_mut(|map| {
            map.insert(
                hwnd,
                Fade {
                    start,
                    end,
                    since: Instant::now(),
                },
            )
        });
        if start != end {
            SetTimer(hwnd, TICK, 15, None);
        }
        redraw(hwnd);
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_MOUSEMOVE => transition(hwnd, true),
            WM_MOUSELEAVE => transition(hwnd, false),
            WM_LBUTTONDOWN => keyboard(false),
            WM_TIMER if w == TICK => {
                if FADES.with_borrow(|map| {
                    map.get(&hwnd)
                        .is_none_or(|f| f.since.elapsed() >= Duration::from_millis(150))
                }) {
                    KillTimer(hwnd, TICK);
                }
                redraw(hwnd);
                return 0;
            }
            WM_NCDESTROY => {
                KillTimer(hwnd, TICK);
                FADES.with_borrow_mut(|map| map.remove(&hwnd));
                RemoveWindowSubclass(hwnd, Some(subclass), TICK);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, w, l)
    }
}

#[test]
fn fade_endpoints_and_midpoint() {
    let f = Fade {
        start: 0.,
        end: 1.,
        since: Instant::now(),
    };
    assert_eq!(f.value(f.since), 0.);
    assert!((f.value(f.since + Duration::from_millis(75)) - 0.5).abs() < 0.001);
    assert_eq!(f.value(f.since + Duration::from_millis(150)), 1.);
}
