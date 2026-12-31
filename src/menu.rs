use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Owned, Result, w};

use crate::monitor::{Device, Snapshot, Status};
use crate::selection::Selection;
use crate::update;

pub const CONNECT: usize = 1;
pub const PAUSE: usize = 2;
pub const STARTUP: usize = 3;
pub const BLUETOOTH: usize = 4;
pub const SOUND: usize = 5;
pub const EXIT: usize = 6;
pub const REFRESH: usize = 7;
pub const CHECK_UPDATE: usize = 8;
pub const AUTO_UPDATE: usize = 9;
pub const PROJECT: usize = 10;
pub const ACCELERATE: usize = 11;
const FIRST_DEVICE: usize = 100;

#[derive(Clone, Default)]
pub struct View {
    pub snapshot: Snapshot,
    pub selected: Selection,
    pub paused: bool,
}

pub struct Popup {
    pub handle: Owned<HMENU>,
    addresses: Vec<u64>,
}

impl Popup {
    // Resolve the command against the exact list that was visible during the click.
    pub fn address(&self, command: usize) -> Option<u64> {
        self.addresses
            .get(command.checked_sub(FIRST_DEVICE)?)
            .copied()
    }
}

impl View {
    pub fn watching(&self) -> Selection {
        if self.paused {
            Selection::new()
        } else {
            self.selected.clone()
        }
    }

    fn connected(&self) -> usize {
        self.snapshot
            .devices
            .iter()
            .filter(|d| self.selected.contains(&d.address) && d.status == Status::Connected)
            .count()
    }

    pub fn title(&self) -> String {
        let count = self.selected.len();
        if self.paused {
            return format!("蓝牙耳机自动连接 · 已暂停自动连接 · 已选 {count} 副");
        }
        if let Some(issue) = self.snapshot.problem {
            return format!("蓝牙耳机自动连接 · {}", issue.label(false));
        }
        if count == 0 {
            return "蓝牙耳机自动连接 · 右键选择自动连接的耳机".into();
        }
        if count == 1
            && let Some(d) = self
                .snapshot
                .devices
                .iter()
                .find(|d| self.selected.contains(&d.address))
        {
            return format!(
                "蓝牙耳机自动连接 · {} · {}",
                self.name(d),
                d.status.label(true)
            );
        }
        format!(
            "蓝牙耳机自动连接 · 已选 {count} 副 · 已连接 {} 副",
            self.connected()
        )
    }

    pub fn icon(&self) -> usize {
        if self.paused || (self.selected.is_empty() && self.snapshot.problem.is_none()) {
            2
        } else if self.connected() > 0 {
            0
        } else {
            1
        }
    }

    fn name(&self, device: &Device) -> String {
        let mut name: String = device.name.chars().take(40).collect();
        if device.name.chars().count() > 40 {
            name.push('…');
        }
        if name.is_empty() {
            name = "蓝牙耳机".into();
        }
        if self.snapshot.devices.iter().any(|other| {
            other.address != device.address
                && other.name.chars().take(40).eq(device.name.chars().take(40))
        }) {
            name.push_str(&format!(" ({:012X})", device.address));
        }
        name
    }

    pub fn build_menu(&self, startup: bool, update: &update::Menu) -> Result<Popup> {
        let mut popup = Popup {
            handle: unsafe { Owned::new(CreatePopupMenu()?) },
            addresses: Vec::new(),
        };
        let menu = *popup.handle;
        let count = self.selected.len();
        let header = format!("自动连接耳机（可多选）\t已选 {count} 副");
        unsafe {
            AppendMenuW(menu, MF_GRAYED, 0, &HSTRING::from(header))?;
            if let Some(issue) = self.snapshot.problem {
                AppendMenuW(menu, MF_GRAYED, 0, &HSTRING::from(issue.label(false)))?;
            } else if self.snapshot.devices.is_empty() {
                AppendMenuW(menu, MF_GRAYED, 0, w!("未找到已配对的立体声耳机"))?;
            }
        }
        for d in &self.snapshot.devices {
            let selected = self.selected.contains(&d.address);
            let watching = !self.paused && selected;
            let label = format!(
                "{}\t{}",
                self.name(d).replace('&', "&&"),
                d.status.label(watching)
            );
            popup.add_device(d.address, &label, selected)?;
        }
        // Missing devices can still be unchecked while their adapter is unavailable.
        for &id in &self.selected {
            if !popup.addresses.contains(&id) {
                popup.add_device(id, &format!("已选耳机 ({id:012X})\t暂不可用"), true)?;
            }
        }
        let can_connect = !self.paused && count > self.connected();
        let pause = if self.paused {
            w!("恢复自动连接")
        } else {
            w!("暂停自动连接")
        };
        unsafe {
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
            AppendMenuW(
                menu,
                if can_connect { MF_ENABLED } else { MF_GRAYED },
                CONNECT,
                w!("立即连接已选耳机"),
            )?;
            AppendMenuW(menu, MF_STRING, REFRESH, w!("刷新耳机列表"))?;
            AppendMenuW(menu, MF_STRING, PAUSE, pause)?;
            AppendMenuW(menu, checked(startup), STARTUP, w!("开机自启"))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
            AppendMenuW(menu, MF_STRING, BLUETOOTH, w!("蓝牙设置…"))?;
            AppendMenuW(menu, MF_STRING, SOUND, w!("声音设置…"))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
            AppendMenuW(
                menu,
                if update.busy { MF_GRAYED } else { MF_STRING },
                CHECK_UPDATE,
                &HSTRING::from(&update.label),
            )?;
            AppendMenuW(
                menu,
                checked(update.automatic),
                AUTO_UPDATE,
                w!("启动时检查更新"),
            )?;
            AppendMenuW(
                menu,
                checked(update.accelerated),
                ACCELERATE,
                w!("加速下载更新"),
            )?;
            AppendMenuW(menu, MF_STRING, PROJECT, w!("GitHub 项目主页"))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
            AppendMenuW(menu, MF_STRING, EXIT, w!("退出"))?;
        }
        Ok(popup)
    }
}

impl Popup {
    fn add_device(&mut self, address: u64, label: &str, enabled: bool) -> Result<()> {
        let id = FIRST_DEVICE + self.addresses.len();
        unsafe { AppendMenuW(*self.handle, checked(enabled), id, &HSTRING::from(label))? };
        self.addresses.push(address);
        Ok(())
    }
}

fn checked(value: bool) -> MENU_ITEM_FLAGS {
    if value { MF_CHECKED } else { MF_UNCHECKED }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update_menu(busy: bool) -> update::Menu {
        update::Menu {
            label: "检查更新…".into(),
            busy,
            automatic: true,
            accelerated: true,
        }
    }

    fn sample() -> View {
        let device = |address, name: &str, status| Device {
            address,
            name: name.into(),
            status,
        };
        View {
            snapshot: Snapshot {
                devices: vec![
                    device(6, "fans耳机", Status::Connected),
                    device(7, "TWS", Status::Offline),
                    device(8, "TWS", Status::Offline),
                ],
                problem: None,
            },
            selected: Selection::from([6, 8]),
            paused: false,
        }
    }

    #[test]
    fn menu_has_independent_checkboxes_and_stable_ids() -> Result<()> {
        let mut view = sample();
        let popup = view.build_menu(true, &update_menu(false))?;
        view.snapshot.devices.reverse();
        for i in 0..3 {
            let cmd = FIRST_DEVICE + i;
            assert_eq!(popup.address(cmd), Some(6 + i as u64));
            let flags = unsafe { GetMenuState(*popup.handle, cmd as u32, MF_BYCOMMAND) };
            assert_eq!(flags & MF_CHECKED.0 != 0, i != 1);
        }
        assert_eq!(popup.address(EXIT), None);
        assert_eq!(popup.address(FIRST_DEVICE + 3), None);
        assert_ne!(
            view.name(&view.snapshot.devices[0]),
            view.name(&view.snapshot.devices[1])
        );
        assert!(view.title().contains("已连接 1 副"));
        Ok(())
    }

    #[test]
    fn paused_menu_keeps_selection_and_disables_requests() -> Result<()> {
        let mut view = sample();
        view.paused = true;
        assert!(view.watching().is_empty());
        let menu = view.build_menu(false, &update_menu(true))?;
        let flags = |id: usize| unsafe { GetMenuState(*menu.handle, id as u32, MF_BYCOMMAND) };
        assert_ne!(flags(CONNECT) & MF_GRAYED.0, 0);
        assert_ne!(flags(FIRST_DEVICE) & MF_CHECKED.0, 0);
        assert_eq!(flags(STARTUP) & MF_CHECKED.0, 0);
        assert_ne!(flags(AUTO_UPDATE) & MF_CHECKED.0, 0);
        assert_ne!(flags(ACCELERATE) & MF_CHECKED.0, 0);
        assert_ne!(flags(CHECK_UPDATE) & MF_GRAYED.0, 0);
        assert_eq!(flags(EXIT) & MF_GRAYED.0, 0);
        view.paused = false;
        assert_eq!(view.watching(), Selection::from([6, 8]));
        Ok(())
    }
}
