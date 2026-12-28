//! One visible notification icon and a per-user sign-in preference.
//! The sign-in launch uses the same Windows consent flow as a manual launch.
use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::{System::Registry::*, UI::Shell::*};

pub const CALLBACK: u32 = WM_APP + 1;
pub const SHOW: u32 = WM_APP + 2;

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: *const u16 = w!("ChimeKey");

fn startup_cmd() -> std::io::Result<Vec<u16>> {
    let path = std::env::current_exe()?;
    let mut value = vec![b'"' as u16];
    value.extend(path.as_os_str().encode_wide());
    value.extend(wide("\" --background"));
    if value.len() > 260 {
        return Err(std::io::Error::other("Move ChimeKey to a shorter path."));
    }
    Ok(value)
}

fn saved() -> std::io::Result<Option<Vec<u16>>> {
    let mut value = vec![0u16; 512];
    let mut len = (value.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(status as i32));
    }
    value.truncate(len as usize / 2);
    Ok(Some(value))
}

pub fn enabled() -> bool {
    saved()
        .ok()
        .flatten()
        .is_some_and(|v| startup_cmd().is_ok_and(|cmd| cmd == v))
}

pub fn startup(on: bool) -> std::io::Result<()> {
    let cmd = startup_cmd()?;
    match saved()? {
        Some(existing) if existing != cmd => {
            return Err(std::io::Error::other(
                "Another installation already owns startup.",
            ));
        }
        None if !on => return Ok(()),
        _ => {}
    }
    let code = unsafe {
        if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(code as i32))
    }
}

pub fn notify(hwnd: HWND, op: u32, status: &str) -> bool {
    let mut n = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: CALLBACK,
        hIcon: unsafe { LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1)) },
        ..Default::default()
    };
    for (pos, ch) in status.encode_utf16().take(127).enumerate() {
        n.szTip[pos] = ch
    }
    unsafe { Shell_NotifyIconW(op, &n) != 0 }
}

pub fn registered(hwnd: HWND) -> bool {
    let icon = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    unsafe { Shell_NotifyIconGetRect(&icon, &mut RECT::default()) >= 0 }
}

pub fn show(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        redraw(hwnd);
    }
}

fn item(menu: HMENU, id: usize, title: &str, available: bool, checked: bool) {
    let mut flags = MF_STRING;
    if !available {
        flags |= MF_GRAYED
    }
    if checked {
        flags |= MF_CHECKED
    }
    unsafe {
        AppendMenuW(menu, flags, id, wide(title).as_ptr());
    }
}

const WINDOW: usize = 1;
const STOP: usize = 2;
const QUIT: usize = 4;
const CANCEL: usize = 5;

pub(super) fn build_menu(app: &App) -> HMENU {
    unsafe {
        let m = CreatePopupMenu();
        if m.is_null() {
            return m;
        }
        let open = IsWindowVisible(app.hwnd) != 0 && IsIconic(app.hwnd) == 0;
        let idle = app.active.is_none() && !app.awaiting_permission;
        let can_start = idle && !app.choices.is_empty();
        let sep = || {
            AppendMenuW(m, MF_SEPARATOR, 0, null());
        };
        item(
            m,
            WINDOW,
            if open && !app.tray_ready {
                "Minimize ChimeKey"
            } else if open {
                "Hide ChimeKey"
            } else {
                "Open ChimeKey"
            },
            !open || idle,
            false,
        );
        SetMenuDefaultItem(m, WINDOW as u32, 0);
        sep();
        if app.importing() {
            item(m, CANCEL, "Cancel import", true, false);
        } else if let Some(active) = &app.active {
            if active.mode.is_meeting() {
                item(
                    m,
                    PAUSE,
                    if active.control.paused() {
                        "Resume meeting"
                    } else {
                        "Pause meeting"
                    },
                    !active.control.stopped(),
                    false,
                );
            }
            item(m, STOP, "Stop recording", !active.control.stopped(), false);
            item(m, CANCEL, "Cancel recording", true, false);
        } else {
            item(m, DICTATE, "Start dictation", can_start, false);
            item(m, MEETING, "Start meeting…", can_start, false);
            item(m, IMPORT, "Import WAV…", can_start, false);
        }
        item(
            m,
            COPY,
            "Copy last transcript",
            idle && app.has_text(),
            false,
        );
        item(m, SAVE, "Save transcript…", idle && app.has_text(), false);
        let languages = CreatePopupMenu();
        if !languages.is_null() {
            for (i, l) in app.choices.iter().enumerate() {
                item(
                    languages,
                    FIRST_LANGUAGE + i,
                    &l.name,
                    true,
                    i == app.selected,
                );
            }
            let flags = if can_start {
                MF_POPUP
            } else {
                MF_POPUP | MF_GRAYED
            };
            AppendMenuW(m, flags, languages as usize, w!("Speech language"));
        }
        sep();
        item(m, SETTINGS, "Settings and vocabulary…", idle, false);
        item(
            m,
            STARTUP,
            "Start with Windows",
            !app.awaiting_permission,
            enabled(),
        );
        item(
            m,
            AUTO,
            "Auto-update",
            !app.awaiting_permission && app.update_task.is_none(),
            updates::auto_enabled(),
        );
        item(
            m,
            CHECK,
            "Check for updates…",
            idle && app.update_task.is_none() && !app.installed,
            false,
        );
        item(m, ABOUT, "About ChimeKey", idle, false);
        sep();
        item(m, QUIT, "Quit ChimeKey", idle, false);
        m
    }
}

// TrackPopupMenu runs a nested message loop. Release APP before entering it
// so lock, suspend, stop and progress notifications are still processed.
pub fn menu(hwnd: HWND) {
    let m = APP.with(|cell| {
        let Ok(state) = cell.try_borrow() else {
            return null_mut();
        };
        state.as_ref().map_or(null_mut(), build_menu)
    });
    if m.is_null() {
        return;
    }
    unsafe {
        let mut position = POINT::default();
        GetCursorPos(&mut position);
        SetForegroundWindow(hwnd);
        let pick = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            position.x,
            position.y,
            0,
            hwnd,
            null(),
        ) as usize;
        DestroyMenu(m);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        if pick != 0 {
            APP.with(|cell| {
                if let Ok(mut state) = cell.try_borrow_mut()
                    && let Some(app) = state.as_mut()
                {
                    dispatch(app, pick);
                }
            });
        }
    }
}

fn dispatch(app: &mut App, pick: usize) {
    if app.awaiting_permission {
        if pick == WINDOW {
            show(app.hwnd);
        }
        return;
    }
    if app.audio_guide.is_some() && pick != QUIT {
        app.action(CLOSE_GUIDE);
    }
    let idle = app.active.is_none();
    let can_start = idle && !app.choices.is_empty();
    unsafe {
        match pick {
            WINDOW if idle && IsWindowVisible(app.hwnd) != 0 && IsIconic(app.hwnd) == 0 => {
                app.close_to_tray();
            }
            WINDOW => show(app.hwnd),
            STOP | CANCEL if !idle => {
                app.stop(pick == CANCEL);
                show(app.hwnd);
            }
            QUIT if idle => {
                DestroyWindow(app.session);
            }
            DICTATE | MEETING if can_start => {
                show(app.hwnd);
                app.action(pick);
                app.start(false);
            }
            STARTUP => app.toggle_startup(!enabled()),
            AUTO if app.update_task.is_none() => {
                app.action(AUTO);
            }
            SETTINGS | CHECK | ABOUT | SAVE | IMPORT if idle => {
                show(app.hwnd);
                if pick == SETTINGS {
                    app.settings = false;
                }
                app.action(pick);
            }
            COPY if idle => app.action(pick),
            PAUSE
                if app
                    .active
                    .as_ref()
                    .is_some_and(|r| r.mode.is_meeting() && !r.control.stopped()) =>
            {
                app.action(pick)
            }
            n if n >= FIRST_LANGUAGE && n - FIRST_LANGUAGE < app.choices.len() && can_start => {
                app.select_language(n - FIRST_LANGUAGE)
            }
            _ => {}
        }
    }
}
