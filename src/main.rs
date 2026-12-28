#![windows_subsystem = "windows"]
mod capture;
mod elevation;
mod engine;
mod input;
mod installation;
mod speech;

mod ui;
mod updates;

fn main() {
    // ChimeKey ships no private DLLs or plug-ins. Resolve late loads in Windows only.
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } == 0 {
        return;
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--check-audio")
    {
        std::process::exit(capture::check_endpoints().into());
    }
    ui::run();
}
