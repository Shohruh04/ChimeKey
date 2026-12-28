//! Per-user Windows integration. All COM objects stay on the calling STA.
use crate::installation::REQUEST_EXIT;
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::*,
    },
    core::{GUID, HSTRING, Interface, PWSTR},
};
use windows_sys::{
    Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*},
    core::w,
};

pub struct Apartment;
impl Apartment {
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub fn exclusive() -> Result<impl Drop> {
    let mutex = unsafe { CreateMutexW(null(), 0, w!("Local\\ChimeKey.Setup.1")) };
    ensure!(!mutex.is_null(), "Could not initialize ChimeKey setup.");
    let handle = Handle(mutex);
    ensure!(
        unsafe { GetLastError() } != ERROR_ALREADY_EXISTS,
        "ChimeKey setup is already open."
    );
    Ok(handle)
}

fn take_path(value: PWSTR) -> Result<PathBuf> {
    let path = unsafe { value.to_string() };
    unsafe {
        CoTaskMemFree(Some(value.as_ptr().cast()));
    }
    Ok(PathBuf::from(path?))
}

pub fn folders() -> Result<[PathBuf; 4]> {
    fn known(id: &GUID) -> Result<PathBuf> {
        take_path(unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)? })
    }
    Ok([
        known(&FOLDERID_LocalAppData)?,
        known(&FOLDERID_Programs)?,
        known(&FOLDERID_Desktop)?,
        known(&FOLDERID_ProgramFiles)?,
    ])
}

pub fn browse(owner: HWND) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )?;
        dialog.SetTitle(windows::core::w!("Choose a folder for ChimeKey"))?;
        if let Err(e) = dialog.Show(Some(windows::Win32::Foundation::HWND(owner))) {
            if e.code().0 as u32 == 0x800704C7 {
                return Ok(None);
            }
            return Err(e.into());
        }
        let mut path = take_path(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?)?;
        if path.file_name().is_none_or(|name| name != "ChimeKey") {
            path.push("ChimeKey")
        }
        Ok(Some(path))
    }
}

pub fn shortcut(file: &Path, exe: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap().as_os_str()))?;
        link.SetDescription(windows::core::w!("Offline voice typing and meeting notes"))?;
        link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
        let save: IPersistFile = link.cast()?;
        save.Save(&HSTRING::from(file.as_os_str()), true)?;
    }
    Ok(())
}

pub fn points_to(file: &Path, exe: &Path) -> Result<bool> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let saved: IPersistFile = link.cast()?;
        saved.Load(&HSTRING::from(file.as_os_str()), STGM_READ)?;
        let mut path = vec![0u16; 32768];
        link.GetPath(&mut path, null_mut(), SLGP_RAWPATH.0 as u32)?;
        let end = path.iter().position(|x| *x == 0).unwrap_or(path.len());
        let mut args = [0u16; 260];
        link.GetArguments(&mut args)?;
        Ok(OsString::from_wide(&path[..end]) == exe && args[0] == 0)
    }
}

// Older portable copies and busy windows require the user to quit from the tray.
// Never terminate a process by name or send a close request to a different copy.
pub fn quit_idle(exe: &Path) -> Result<()> {
    unsafe {
        let window = FindWindowW(w!("ChimeKey.Session"), null());
        if window.is_null() {
            return Ok(());
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let proc = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        ensure!(
            !proc.is_null(),
            "Quit ChimeKey from the tray, then try again."
        );
        let proc = Handle(proc);
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        ensure!(
            QueryFullProcessImageNameW(proc.0, 0, buf.as_mut_ptr(), &mut len) != 0,
            "Could not verify the running copy."
        );
        let running = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        ensure!(
            running == exe,
            "Another copy is open. Quit ChimeKey from the tray first."
        );
        let mut result = 0;
        if SendMessageTimeoutW(
            window,
            REQUEST_EXIT,
            0,
            0,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            3000,
            &mut result,
        ) == 0
            || result != 1
        {
            bail!("Save any work, finish recording, then choose Quit ChimeKey in the tray.");
        }
        ensure!(
            WaitForSingleObject(proc.0, 6000) == WAIT_OBJECT_0,
            "ChimeKey is still closing. Try again shortly."
        );
    }
    Ok(())
}

pub fn free_space(parent: &Path, bytes: u64) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = parent.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            null_mut(),
            null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error()).context("Could not check the selected drive");
    }
    ensure!(
        free >= bytes + 2 * 1024 * 1024,
        "There is not enough free space on the selected drive."
    );
    Ok(())
}
