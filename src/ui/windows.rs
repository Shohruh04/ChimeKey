//! Bind the native session and Windows input method to the GPUI event loop.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{
        Controls::EM_SETLIMITTEXT,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    },
};

thread_local! {
    pub(super) static GUI: RefCell<Option<gpui::AsyncApp>> = const { RefCell::new(None) };
    static QUEUED: Cell<bool> = const {Cell::new(false)};
}

pub fn connect(cx: &gpui::App) {
    GUI.set(Some(cx.to_async()));
}
pub fn disconnect() {
    GUI.take();
}
pub fn redraw(_: HWND) {
    GUI.with_borrow(|ctx| {
        if let Some(cx) = ctx
            && !QUEUED.replace(true)
        {
            // Windows also dispatches notifications inside native modal loops.
            // Return to GPUI before borrowing its application state.
            cx.spawn(async |cx| {
                QUEUED.set(false);
                cx.refresh();
            })
            .detach();
        }
    });
}
pub fn copy_text(text: String) {
    GUI.with_borrow(|ctx| {
        if let Some(cx) = ctx {
            cx.spawn(async move |cx| {
                cx.update(|cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)))
            })
            .detach();
        }
    });
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn menu_position(hwnd: HWND, x: i32, y: i32) -> POINT {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let mut pt = POINT {
            x: x * r.right / WIDTH,
            y: y * r.bottom / HEIGHT,
        };
        ClientToScreen(hwnd, &mut pt);
        pt
    }
}

// Windows' edit control provides native IME composition and accessible editing for
// international names. The surrounding field and all actions are drawn by GPUI.
pub struct Vocabulary {
    input: HWND,
    font: HFONT,
}
impl Vocabulary {
    pub fn new(hwnd: HWND, session: HWND) -> Self {
        unsafe {
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            let x = |n| n * rect.right / WIDTH;
            let y = |n| n * rect.bottom / HEIGHT;
            let font = CreateFontW(
                -y(16),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            let input = CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                x(78),
                y(296),
                x(685),
                y(25),
                hwnd,
                109 as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            if !input.is_null() {
                SendMessageW(input, WM_SETFONT, font as usize, 0);
                SendMessageW(input, EM_SETLIMITTEXT, 800, 0);
                SetWindowSubclass(input, Some(edit_proc), 1, hwnd as usize);
            }
            SetWindowSubclass(hwnd, Some(parent_proc), 1, session as usize);
            Self { input, font }
        }
    }
    pub fn text(&self) -> String {
        unsafe {
            let mut buf = [0u16; 801];
            let len = GetWindowTextW(self.input, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }
    pub fn show(&self, visible: bool) {
        if self.input.is_null() {
            return;
        }
        unsafe {
            if !visible && GetFocus() == self.input {
                SetFocus(GetParent(self.input));
            }
            ShowWindow(
                self.input,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
    }
}
impl Drop for Vocabulary {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.input) != 0 {
                DestroyWindow(self.input);
            }
            DeleteObject(self.font);
        }
    }
}
unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    message: u32,
    wp: usize,
    lp: isize,
    id: usize,
    parent: usize,
) -> isize {
    unsafe {
        if message == WM_KEYDOWN && matches!(wp as u16, VK_TAB | VK_RETURN | VK_ESCAPE) {
            SetFocus(parent as HWND);
            return 0;
        }
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(edit_proc), id);
        }
        DefSubclassProc(hwnd, message, wp, lp)
    }
}
unsafe extern "system" fn parent_proc(
    hwnd: HWND,
    message: u32,
    wp: usize,
    lp: isize,
    id: usize,
    session: usize,
) -> isize {
    unsafe {
        match message {
            WM_CTLCOLOREDIT if GetDlgCtrlID(lp as HWND) == 109 => {
                let dc = wp as HDC;
                let bg = kit::PANEL.swap_bytes() >> 8;
                SetBkColor(dc, bg);
                SetTextColor(dc, kit::INK.swap_bytes() >> 8);
                SetDCBrushColor(dc, bg);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_SIZE if wp == SIZE_MINIMIZED as usize && session != 0 => {
                PostMessageW(session as HWND, WM_SIZE, wp, lp);
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(parent_proc), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wp, lp)
    }
}
