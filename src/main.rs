#![windows_subsystem = "windows"]

mod audio;
mod menu;
mod monitor;
mod selection;
mod startup;
mod tray;
mod update;

use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{E_FAIL, ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
};
use windows::core::{Error, HSTRING, Owned, Result, w};

fn show_error(message: &str) {
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("蓝牙耳机自动连接"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn start() -> Result<()> {
    let mode = std::env::args_os().nth(1).unwrap_or_default();
    if mode == "--exit" {
        return tray::request_exit();
    }
    let start = Instant::now();
    let _instance = loop {
        let mutex = unsafe {
            Owned::new(CreateMutexW(
                None,
                false,
                w!("Local\\FansTray.Stereo.Monitor"),
            )?)
        };
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            break mutex;
        }
        if mode != "--after-update" {
            return Ok(());
        }
        // Let the previous instance finish its normal tray and audio cleanup.
        drop(mutex);
        if start.elapsed() >= Duration::from_secs(30) {
            return Err(Error::new(E_FAIL, "旧版本尚未退出，请稍后重新启动程序。"));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let migrated = startup::migrate()?;
    if mode == "--enable-startup" && !migrated {
        startup::set_enabled(true)?;
    }
    tray::run(migrated, mode == "--check-update")
}

fn main() {
    if let Err(e) = start() {
        show_error(&format!("无法启动耳机自动连接。\n{e}"));
    }
}
