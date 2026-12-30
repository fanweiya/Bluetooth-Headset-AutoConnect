#![windows_subsystem = "windows"]

mod audio;
mod menu;
mod monitor;
mod selection;
mod startup;
mod tray;

use windows::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
};
use windows::core::{HSTRING, Owned, Result, w};

fn show_error(message: &str) {
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("FansTray"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn start() -> Result<()> {
    let _instance = unsafe {
        Owned::new(CreateMutexW(
            None,
            false,
            w!("Local\\FansTray.Stereo.Monitor"),
        )?)
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--enable-startup")
    {
        startup::set_enabled(true)?;
    }
    tray::run()
}

fn main() {
    if let Err(e) = start() {
        show_error(&format!("无法启动耳机自动连接。\n{e}"));
    }
}
