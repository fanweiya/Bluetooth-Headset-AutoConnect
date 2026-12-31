use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{Error, HRESULT};

use crate::{audio::Headset, selection::Selection};

const RETRY: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_secs(2);
const SCAN: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Checking,
    Connected,
    Offline,
    NoRadio,
    NoOutput,
    Disabled,
    Failed(HRESULT),
}

impl From<Error> for Status {
    fn from(error: Error) -> Self {
        Self::Failed(error.code())
    }
}

impl Status {
    pub fn label(self, watching: bool) -> String {
        match self {
            Self::Checking => "正在查找耳机",
            Self::Connected => "已连接",
            Self::Offline if watching => "自动重试中",
            Self::Offline => "未连接",
            Self::NoRadio => "蓝牙不可用",
            Self::NoOutput => "设备不可用",
            Self::Disabled => "播放已禁用",
            Self::Failed(hr) => return format!("错误 0x{:08X}", hr.0),
        }
        .into()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub address: u64,
    pub name: String,
    pub status: Status,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub devices: Vec<Device>,
    pub problem: Option<Status>,
}

pub enum Command {
    Watch(Selection),
    Refresh,
    Connect,
    Stop,
}

#[derive(Default)]
struct Schedule {
    selected: Selection,
    attempts: BTreeMap<u64, (Instant, Option<Status>)>,
    // 全局错峰时刻独立保存：取消某台设备只清它的条目，不提前放行下一台。
    radio_ready_at: Option<Instant>,
}

impl Schedule {
    fn watch(&mut self, ids: Selection) {
        self.attempts.retain(|id, _| ids.contains(id));
        self.selected = ids;
    }

    // Start at most one request per poll so offline devices share the radio fairly.
    fn next(&mut self, devices: &[Device], now: Instant) -> Option<u64> {
        let eligible =
            |d: &Device| self.selected.contains(&d.address) && d.status == Status::Offline;
        self.attempts
            .retain(|id, _| devices.iter().any(|d| d.address == *id && eligible(d)));
        // A burst of checkbox commands must not start multiple radio requests at once.
        if self.radio_ready_at.is_some_and(|ready| now < ready) {
            return None;
        }
        devices
            .iter()
            .filter(|d| eligible(d))
            .filter(|d| {
                self.attempts
                    .get(&d.address)
                    .is_none_or(|(due, _)| now >= *due)
            })
            .min_by_key(|d| self.attempts.get(&d.address).map(|(due, _)| *due))
            .map(|d| d.address)
    }

    fn record(&mut self, id: u64, now: Instant, error: Option<Status>) {
        self.attempts.insert(id, (now + RETRY, error));
        self.radio_ready_at = Some(now + POLL);
    }

    fn reset(&mut self) {
        self.attempts.clear();
        self.radio_ready_at = None;
    }

    fn poll(&mut self, headsets: &[Headset]) -> Snapshot {
        let mut devices: Vec<_> = headsets
            .iter()
            .map(|d| Device {
                address: d.address,
                name: d.name.clone(),
                status: d.state(),
            })
            .collect();
        let now = Instant::now();
        if let Some(id) = self.next(&devices, now)
            && let Some(device) = headsets.iter().find(|d| d.address == id)
        {
            let error = device.reconnect().err().map(Status::from);
            self.record(id, now, error);
        }
        for device in &mut devices {
            if let Some((_, Some(error))) = self.attempts.get(&device.address) {
                device.status = *error;
            }
        }
        Snapshot {
            devices,
            problem: None,
        }
    }
}

pub fn run(commands: Receiver<Command>, notify: impl Fn(Snapshot)) {
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() } {
        notify(Snapshot {
            problem: Some(e.into()),
            ..Default::default()
        });
        return;
    }
    // Drop all audio objects on their owning thread before uninitializing COM.
    watch(commands, notify);
    unsafe { CoUninitialize() };
}

fn watch(commands: Receiver<Command>, notify: impl Fn(Snapshot)) {
    let mut schedule = Schedule::default();
    let mut headsets = Vec::new();
    let mut refresh_at = Instant::now();
    let mut problem = None;
    let mut last = None;
    loop {
        if Instant::now() >= refresh_at {
            match Headset::list() {
                Ok(list) => {
                    headsets = list;
                    problem = None;
                }
                Err(e) => {
                    headsets.clear();
                    problem = Some(e);
                }
            }
            let wait = if headsets.is_empty() { RETRY } else { SCAN };
            refresh_at = Instant::now() + wait;
        }
        let mut snapshot = schedule.poll(&headsets);
        snapshot.problem = problem;
        if last.as_ref() != Some(&snapshot) {
            notify(snapshot.clone());
            last = Some(snapshot);
        }
        let first = match commands.recv_timeout(POLL) {
            Ok(command) => command,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => continue,
        };
        for command in std::iter::once(first).chain(commands.try_iter()) {
            match command {
                Command::Stop => return,
                Command::Watch(ids) => schedule.watch(ids),
                Command::Refresh => refresh_at = Instant::now(),
                Command::Connect => {
                    schedule.reset();
                    refresh_at = Instant::now();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(address: u64, status: Status) -> Device {
        Device {
            address,
            name: format!("Test {address}"),
            status,
        }
    }

    #[test]
    fn separate_retry_timers_do_not_starve_other_headsets() {
        let mut s = Schedule::default();
        s.watch(Selection::from([1, 2, 3, 4]));
        let mut devices = vec![
            device(1, Status::Offline),
            device(2, Status::Offline),
            device(3, Status::Connected),
            device(4, Status::Disabled),
            device(5, Status::Offline),
        ];
        let t = Instant::now();
        assert_eq!(s.next(&devices, t), Some(1));
        s.record(1, t, Some(Status::NoOutput));
        assert_eq!(s.next(&devices, t + Duration::from_millis(50)), None);
        assert_eq!(s.next(&devices, t + POLL), Some(2));
        s.record(2, t + POLL, None);
        assert_eq!(s.next(&devices, t + POLL * 2), None);
        assert_eq!(s.next(&devices, t + RETRY), Some(1));
        devices[0].status = Status::Connected;
        assert_eq!(s.next(&devices, t + RETRY), None);
        assert!(!s.attempts.contains_key(&1));
        assert_eq!(s.next(&devices, t + RETRY + POLL), Some(2));
    }

    #[test]
    fn each_selected_headset_keeps_retrying_after_a_long_idle_period() {
        let mut s = Schedule::default();
        s.watch(Selection::from([1, 2, 3]));
        let devices = [1, 2, 3, 4].map(|address| device(address, Status::Offline));
        let start = Instant::now();
        let mut attempts = [0; 4];
        for tick in 0..1800 {
            let now = start + POLL * tick;
            if let Some(id) = s.next(&devices, now) {
                attempts[id as usize - 1] += 1;
                s.record(id, now, None);
            }
        }
        assert_eq!(attempts, [360, 360, 360, 0]);
    }

    #[test]
    fn pause_and_unchecking_stop_all_future_attempts() {
        let mut s = Schedule::default();
        let devices = vec![device(1, Status::Offline), device(2, Status::Offline)];
        let t = Instant::now();
        s.watch(Selection::from([2]));
        assert_eq!(s.next(&devices, t), Some(2));
        s.record(2, t, None);
        s.watch(Selection::new());
        assert!(s.attempts.is_empty());
        assert_eq!(s.next(&devices, t + RETRY), None);
        s.watch(Selection::from([1]));
        assert_eq!(s.next(&devices, t + RETRY), Some(1));
    }

    #[test]
    fn cancelling_one_headset_keeps_radio_stagger() {
        let mut s = Schedule::default();
        s.watch(Selection::from([1, 2]));
        let devices = vec![device(1, Status::Offline), device(2, Status::Offline)];
        let t = Instant::now();
        assert_eq!(s.next(&devices, t), Some(1));
        s.record(1, t, None);
        // 取消 A 后全局错峰仍在，B 不得提前发起。
        s.watch(Selection::from([2]));
        assert_eq!(s.next(&devices, t + Duration::from_millis(50)), None);
        assert_eq!(s.next(&devices, t + Duration::from_millis(1999)), None);
        assert_eq!(s.next(&devices, t + POLL), Some(2));
    }
}
