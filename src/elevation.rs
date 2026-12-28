//! Ask Windows for consent before opening the desktop app or setup.
//! Only the current executable and fixed launch modes can cross the UAC boundary.
use std::{io, os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
        UI::{
            Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::{MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL},
        },
    },
    core::w,
};

fn elevated() -> io::Result<bool> {
    let mut token = null_mut();
    let mut info = TOKEN_ELEVATION::default();
    let mut size = 0;
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut info as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let result = if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(info.TokenIsElevated != 0)
        };
        CloseHandle(token);
        result
    }
}

#[derive(Debug, PartialEq)]
enum Launch {
    Continue,
    Request,
    Blocked,
}

fn launch(elevated: bool, requested: bool) -> Launch {
    match (elevated, requested) {
        (true, _) => Launch::Continue,
        (false, false) => Launch::Request,
        (false, true) => Launch::Blocked,
    }
}

fn request(background: bool) -> io::Result<bool> {
    let requested = std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--uac-requested");
    match launch(elevated()?, requested) {
        Launch::Continue => return Ok(true),
        Launch::Blocked => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "The process is still restricted.",
            ));
        }
        Launch::Request => {}
    }
    let exe = std::env::current_exe()?;
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let enable_startup = std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--enable-startup");
    let mut command = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: file.as_ptr(),
        lpParameters: match (background, enable_startup) {
            (true, true) => w!("--uac-requested --background --enable-startup"),
            (true, false) => w!("--uac-requested --background"),
            (false, true) => w!("--uac-requested --enable-startup"),
            (false, false) => w!("--uac-requested"),
        },
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut command) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_CANCELLED as i32) {
            return Err(error);
        }
    }
    // A declined request and a successful handoff both end this process.
    Ok(false)
}

pub fn approved(background: bool) -> bool {
    request(background).unwrap_or_else(|error| {
        let message: Vec<u16> = format!(
            "Windows could not grant administrator access.\n\n{error}\n\n\
             Check your Windows account or contact your administrator.\0"
        )
        .encode_utf16()
        .collect();
        unsafe {
            MessageBoxW(null_mut(), message.as_ptr(), w!("ChimeKey"), MB_ICONERROR);
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_elevated_process_can_continue_and_never_prompt_twice() {
        assert_eq!(launch(false, false), Launch::Request);
        assert_eq!(launch(false, true), Launch::Blocked);
        assert_eq!(launch(true, false), Launch::Continue);
        assert_eq!(launch(true, true), Launch::Continue);
        assert!(elevated().is_ok());
    }
}
