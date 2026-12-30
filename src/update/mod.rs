mod http;
mod install;
mod release;

use std::cell::{Cell, RefCell};
use std::sync::mpsc::{self, Receiver, Sender};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};
use windows_registry::CURRENT_USER;

use release::Release;

pub const READY: u32 = WM_APP + 3;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const SETTINGS: &str = r"Software\FansTray";
pub const AUTO: Setting = Setting("CheckOnStartup");
pub const ACCELERATE: Setting = Setting("AccelerateDownloads");

pub struct Setting(&'static str);

impl Setting {
    pub fn enabled(&self) -> bool {
        CURRENT_USER
            .open(SETTINGS)
            .and_then(|key| key.get_u32(self.0))
            .unwrap_or(1)
            != 0
    }

    pub fn toggle(&self) -> Result<()> {
        CURRENT_USER
            .create(SETTINGS)?
            .set_u32(self.0, u32::from(!self.enabled()))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Idle,
    Automatic,
    Manual,
    Download,
}

enum Reply {
    Checked(Option<Release>),
    Downloaded(String, Vec<u8>),
}

type Response = std::result::Result<Reply, String>;

pub struct Menu {
    pub label: String,
    pub busy: bool,
    pub automatic: bool,
    pub accelerated: bool,
}

pub struct Updater {
    window: HWND,
    job: Cell<Job>,
    available: RefCell<Option<String>>,
    sender: Sender<Response>,
    receiver: Receiver<Response>,
}

impl Updater {
    pub fn new(window: HWND) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            window,
            job: Cell::new(Job::Idle),
            available: RefCell::new(None),
            sender,
            receiver,
        }
    }

    pub fn menu(&self) -> Menu {
        let label = match self.job.get() {
            Job::Idle => self
                .available
                .borrow()
                .as_ref()
                .map(|v| format!("更新到 v{v}…"))
                .unwrap_or_else(|| "检查更新…".into()),
            Job::Automatic | Job::Manual => "正在检查更新…".into(),
            Job::Download => "正在下载并校验…".into(),
        };
        Menu {
            label: format!("{label}\tv{VERSION}"),
            busy: self.job.get() != Job::Idle,
            automatic: AUTO.enabled(),
            accelerated: ACCELERATE.enabled(),
        }
    }

    pub fn hint(&self) -> String {
        self.available
            .borrow()
            .as_ref()
            .map(|v| format!(" · 可更新到 v{v}"))
            .unwrap_or_default()
    }

    pub fn check(&self, manual: bool) -> Result<()> {
        self.start(if manual { Job::Manual } else { Job::Automatic }, || {
            release::check(VERSION).map(Reply::Checked)
        })
    }

    fn start(&self, job: Job, work: impl FnOnce() -> Response + Send + 'static) -> Result<()> {
        if self.job.get() != Job::Idle {
            return Ok(());
        }
        let sender = self.sender.clone();
        let hwnd = self.window.0 as usize;
        // A network worker can only report data. Installation runs on the UI
        // thread after confirmation, so closing the app cancels a pending job.
        std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                if sender.send(work()).is_ok() {
                    unsafe {
                        let _ = PostMessageW(Some(HWND(hwnd as _)), READY, WPARAM(0), LPARAM(0));
                    }
                }
            })?;
        self.job.set(job);
        Ok(())
    }

    pub fn finish(&self) -> bool {
        let Ok(reply) = self.receiver.try_recv() else {
            return false;
        };
        let job = self.job.get();
        match reply {
            Ok(Reply::Checked(release)) => {
                *self.available.borrow_mut() = release.as_ref().map(|r| r.version.clone());
                if job == Job::Manual {
                    if let Some(release) = release {
                        self.offer(release);
                        return false;
                    }
                    self.dialog(
                        &format!("当前已是最新版本 v{VERSION}。"),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
            }
            Ok(Reply::Downloaded(version, bytes)) => match install::install(&bytes, &version) {
                Ok(()) => return true,
                Err(e) => self.dialog(&e, MB_OK | MB_ICONERROR),
            },
            Err(e) if job != Job::Automatic => self.dialog(&e, MB_OK | MB_ICONWARNING),
            Err(_) => {}
        }
        self.job.set(Job::Idle);
        false
    }

    fn offer(&self, release: Release) {
        let accelerated = ACCELERATE.enabled();
        let source = if accelerated {
            "优先使用 gh-proxy.com 和 gh-proxy.org 加速，失败后直连 GitHub。"
        } else {
            "直接从 GitHub 下载。"
        };
        let message = format!(
            "当前版本 v{VERSION}，最新版本 v{}。\n\n{source}\n通过 GitHub 的 SHA-256 校验后会自动重启程序，保留耳机选择和自启设置。\n\n现在下载并安装吗？",
            release.version
        );
        let confirm = unsafe {
            MessageBoxW(
                Some(self.window),
                &HSTRING::from(message),
                w!("蓝牙耳机自动连接 · 更新"),
                MB_YESNO | MB_ICONINFORMATION | MB_DEFBUTTON2 | MB_SETFOREGROUND,
            )
        };
        self.job.set(Job::Idle);
        if confirm == IDYES
            && let Err(e) = self.start(Job::Download, move || {
                let bytes = release.download(accelerated)?;
                Ok(Reply::Downloaded(release.version, bytes))
            })
        {
            self.dialog(&format!("无法开始下载。\n{e}"), MB_OK | MB_ICONERROR);
        }
    }

    fn dialog(&self, text: &str, flags: MESSAGEBOX_STYLE) {
        unsafe {
            let _ = MessageBoxW(
                Some(self.window),
                &HSTRING::from(text),
                w!("蓝牙耳机自动连接 · 更新"),
                flags | MB_SETFOREGROUND,
            );
        }
    }
}
