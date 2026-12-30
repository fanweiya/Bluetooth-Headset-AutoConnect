use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};

use windows::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW},
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

use crate::menu::{self, View};
use crate::monitor::{self, Command, Snapshot, Status};
use crate::{selection, show_error, startup, update};

const CLASS: PCWSTR = w!("FansTray.NotificationWindow");
const ICON_EVENT: u32 = WM_APP + 1;
const STATUS_EVENT: u32 = WM_APP + 2;
const ICON_RETRY: usize = 1;

thread_local! {
    static TRAY: RefCell<Option<Rc<Tray>>> = const { RefCell::new(None) };
}

struct Tray {
    window: HWND,
    taskbar_created: u32,
    view: RefCell<View>,
    first_run: Cell<bool>,
    menu_open: Cell<bool>,
    commands: Sender<Command>,
    updates: Receiver<Snapshot>,
    updater: update::Updater,
    icons: [HICON; 3],
}

pub fn request_exit() -> Result<()> {
    unsafe {
        if let Ok(window) = FindWindowW(CLASS, None) {
            PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
    }
    Ok(())
}

pub fn run(migrated: bool, check_now: bool) -> Result<()> {
    // Windows shell operations and their callbacks require a live STA on this thread.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
    }
    let result = run_window(migrated, check_now);
    unsafe { CoUninitialize() };
    result
}

fn run_window(migrated: bool, check_now: bool) -> Result<()> {
    let saved = selection::load()?;
    let (commands, requests) = mpsc::channel();
    let (out, updates) = mpsc::channel();
    let instance = unsafe { GetModuleHandleW(None)? }.into();
    let window = create_window(instance)?;
    let tray = Rc::new(Tray {
        window,
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        view: RefCell::new(View {
            snapshot: Snapshot {
                problem: Some(Status::Checking),
                ..Default::default()
            },
            selected: saved.clone().unwrap_or_default(),
            paused: false,
        }),
        first_run: Cell::new(migrated && saved.is_none()),
        menu_open: Cell::new(false),
        commands,
        updates,
        updater: update::Updater::new(window),
        icons: [
            load_icon(instance, 2)?,
            load_icon(instance, 3)?,
            load_icon(instance, 4)?,
        ],
    });

    let handle = window.0 as usize;
    let worker = std::thread::Builder::new()
        .name("bluetooth".into())
        .spawn(move || {
            monitor::run(requests, |snapshot| {
                if out.send(snapshot).is_ok() {
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(handle as _)),
                            STATUS_EVENT,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            });
        })?;
    TRAY.with_borrow_mut(|slot| *slot = Some(tray.clone()));
    tray.update_icon(NIM_ADD);
    tray.apply_selection();
    if check_now || update::AUTO.enabled() {
        let _ = tray.updater.check(check_now);
    }
    let result = pump_messages();

    // Exit only after the popup and the window callback have unwound. Join the
    // worker before the shell and audio libraries release their process state.
    let _ = tray.commands.send(Command::Stop);
    let joined = worker.join();
    unsafe {
        let _ = KillTimer(Some(window), ICON_RETRY);
    }
    tray.update_icon(NIM_DELETE);
    TRAY.with_borrow_mut(|slot| *slot = None);
    unsafe {
        DestroyWindow(window)?;
    }
    if joined.is_err() {
        return Err(Error::new(E_FAIL, "蓝牙监控线程意外终止。"));
    }
    result
}

fn create_window(instance: HINSTANCE) -> Result<HWND> {
    let class = WNDCLASSW {
        hInstance: instance,
        lpszClassName: CLASS,
        lpfnWndProc: Some(window_proc),
        ..Default::default()
    };
    unsafe {
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        // A hidden top-level window receives shell recreation and resume broadcasts.
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("蓝牙耳机自动连接"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn pump_messages() -> Result<()> {
    let mut msg = MSG::default();
    unsafe {
        loop {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                0 => return Ok(()),
                -1 => return Err(Error::from_thread()),
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn load_icon(instance: HINSTANCE, resource: usize) -> Result<HICON> {
    unsafe {
        let image = LoadImageW(
            Some(instance),
            PCWSTR(resource as _),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        )?;
        Ok(HICON(image.0))
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Do not hold a RefCell borrow across reentrant Win32 calls.
    let tray = TRAY.with_borrow(Clone::clone);
    if tray.is_some_and(|app| app.handle(msg, w, l)) {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

impl Tray {
    fn handle(&self, msg: u32, w: WPARAM, l: LPARAM) -> bool {
        match msg {
            update::READY => {
                if self.updater.finish() {
                    self.quit();
                } else {
                    self.update_icon(NIM_MODIFY);
                }
            }
            STATUS_EVENT => {
                if let Some(snapshot) = self.updates.try_iter().last() {
                    self.receive(snapshot);
                }
            }
            ICON_EVENT => {
                let event = l.0 as u32 & 0xffff;
                if [NIN_SELECT, NIN_SELECT | NINF_KEY, WM_CONTEXTMENU].contains(&event)
                    && !self.menu_open.replace(true)
                {
                    if let Err(e) = self.menu() {
                        show_error(&format!("无法执行托盘操作。\n{e}"));
                    }
                    self.menu_open.set(false);
                }
            }
            WM_TIMER if w.0 == ICON_RETRY => self.update_icon(NIM_ADD),
            WM_POWERBROADCAST if w.0 == PBT_APMRESUMEAUTOMATIC as usize => {
                let _ = self.commands.send(Command::Connect);
                return false;
            }
            WM_CLOSE => self.quit(),
            other if other != 0 && other == self.taskbar_created => self.update_icon(NIM_ADD),
            _ => return false,
        }
        true
    }

    fn quit(&self) {
        unsafe {
            if self.menu_open.get() {
                let _ = EndMenu();
            }
            PostQuitMessage(0);
        }
    }

    fn receive(&self, snapshot: Snapshot) {
        if self.first_run.get() && !snapshot.devices.is_empty() {
            let ids = selection::legacy(&snapshot.devices);
            self.first_run.set(false);
            if let Err(e) = selection::save(&ids) {
                show_error(&format!("无法保存初始耳机选择。\n{e}"));
            }
            self.view.borrow_mut().selected = ids;
            self.apply_selection();
        }
        self.view.borrow_mut().snapshot = snapshot;
        self.update_icon(NIM_MODIFY);
    }

    fn apply_selection(&self) {
        let _ = self
            .commands
            .send(Command::Watch(self.view.borrow().watching()));
    }

    fn toggle(&self, address: u64) -> Result<()> {
        let mut selected = self.view.borrow().selected.clone();
        if !selected.remove(&address) {
            selected.insert(address);
        }
        selection::save(&selected)?;
        self.view.borrow_mut().selected = selected;
        self.apply_selection();
        self.update_icon(NIM_MODIFY);
        Ok(())
    }

    fn update_icon(&self, operation: NOTIFY_ICON_MESSAGE) {
        let (title, icon) = {
            let view = self.view.borrow();
            (view.title() + &self.updater.hint(), self.icons[view.icon()])
        };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP,
            uCallbackMessage: ICON_EVENT,
            hIcon: icon,
            ..Default::default()
        };
        for (slot, ch) in data.szTip[..127].iter_mut().zip(title.encode_utf16()) {
            *slot = ch;
        }
        unsafe {
            if operation == NIM_DELETE {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                return;
            }
            let _ = SetWindowTextW(self.window, &HSTRING::from(title));
            let ok = Shell_NotifyIconW(operation, &data).as_bool();
            if ok || (operation == NIM_ADD && Shell_NotifyIconW(NIM_MODIFY, &data).as_bool()) {
                let _ = KillTimer(Some(self.window), ICON_RETRY);
                if operation == NIM_ADD {
                    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
                }
            } else {
                SetTimer(Some(self.window), ICON_RETRY, 3000, None);
            }
        }
    }

    fn menu(&self) -> Result<()> {
        let mut pos = POINT::default();
        unsafe {
            GetCursorPos(&mut pos)?;
            let _ = SetForegroundWindow(self.window);
        }
        // Reopen at the original anchor so consecutive choices need no extra tray click.
        loop {
            let startup = startup::enabled();
            let view = self.view.borrow().clone();
            let popup = view.build_menu(startup, &self.updater.menu())?;
            let flags =
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN;
            let id = unsafe {
                TrackPopupMenu(*popup.handle, flags, pos.x, pos.y, None, self.window, None).0
                    as usize
            };
            let address = popup.address(id);
            drop(popup);
            if let Some(address) = address {
                self.toggle(address)?;
                continue;
            }
            unsafe {
                let _ = PostMessageW(Some(self.window), WM_NULL, WPARAM(0), LPARAM(0));
            }
            self.action(id, startup)?;
            break;
        }
        Ok(())
    }

    fn action(&self, id: usize, startup_enabled: bool) -> Result<()> {
        match id {
            menu::CONNECT => {
                let _ = self.commands.send(Command::Connect);
            }
            menu::REFRESH => {
                let _ = self.commands.send(Command::Refresh);
            }
            menu::PAUSE => {
                let paused = self.view.borrow().paused;
                self.view.borrow_mut().paused = !paused;
                self.apply_selection();
                self.update_icon(NIM_MODIFY);
            }
            menu::STARTUP => startup::set_enabled(!startup_enabled)?,
            menu::CHECK_UPDATE => self.updater.check(true)?,
            menu::AUTO_UPDATE => update::AUTO.toggle()?,
            menu::ACCELERATE => update::ACCELERATE.toggle()?,
            menu::PROJECT => self.open_uri(&HSTRING::from(env!("CARGO_PKG_REPOSITORY"))),
            menu::BLUETOOTH => self.open_uri(w!("ms-settings:bluetooth")),
            menu::SOUND => self.open_uri(w!("ms-settings:sound")),
            menu::EXIT => unsafe {
                PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            },
            _ => (),
        }
        Ok(())
    }

    fn open_uri(&self, uri: impl windows::core::Param<PCWSTR>) {
        let result = unsafe {
            ShellExecuteW(
                Some(self.window),
                w!("open"),
                uri,
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if result.0 as usize <= 32 {
            show_error("无法打开链接或系统设置。");
        }
    }
}
