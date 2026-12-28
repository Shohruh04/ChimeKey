#![windows_subsystem = "windows"]
#[path = "../../src/elevation.rs"]
mod elevation;
mod engine;
mod files;
#[path = "../../src/installation.rs"]
mod installation;
mod platform;
mod ui;
use anyhow::Result;
use windows_sys::Win32::{System::LibraryLoader::*, UI::WindowsAndMessaging::*};

fn run() -> Result<()> {
    let _lock = platform::exclusive()?;
    let _com = platform::Apartment::new()?;
    let paths = engine::Locations::current()?;
    // Explorer may have started Uninstall.exe with its working directory inside the install.
    if !cfg!(feature = "bundle") {
        std::env::set_current_dir(platform::folders()?[0].as_path())?;
    }
    let plan = engine::Plan::new(paths, !cfg!(feature = "bundle"))?;
    ui::run(plan)
}

fn main() {
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } == 0 {
        return;
    }
    if !elevation::approved(false) {
        return;
    }
    if let Err(err) = run() {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                ui::wide(&format!("{err:#}")).as_ptr(),
                windows_sys::core::w!("ChimeKey Setup"),
                MB_OK | MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}
