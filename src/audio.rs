use std::collections::BTreeMap;

use windows::Win32::{
    Devices::Bluetooth::*,
    Foundation::{ERROR_NO_MORE_ITEMS, ERROR_NOT_FOUND, HANDLE},
    Media::{Audio::*, KernelStreaming::*},
    System::Com::*,
};
use windows::core::{Error, HSTRING, Owned, Result as WinResult};

use crate::monitor::Status;

const AUDIO_SINK: &str = "bthenum#{0000110b-0000-1000-8000-00805f9b34fb}";

fn device_name(name: &[u16]) -> String {
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..end])
        .trim()
        .replace(char::is_control, " ")
}

fn radio_available() -> bool {
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    let mut radio = HANDLE::default();
    unsafe {
        let Ok(search) = BluetoothFindFirstRadio(&params, &mut radio) else {
            return false;
        };
        let _search = Owned::new(search);
        let _radio = Owned::new(radio);
        true
    }
}

// Only read authenticated records. Never start discovery or initiate pairing.
fn paired_devices() -> Result<BTreeMap<u64, String>, Status> {
    let query = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: true.into(),
        ..Default::default()
    };
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };
    let mut found = BTreeMap::new();
    unsafe {
        let handle = match BluetoothFindFirstDevice(&query, &mut info) {
            Ok(search) => Owned::new(search),
            Err(_) if !radio_available() => return Err(Status::NoRadio),
            Err(e) if end_of_list(&e) => return Ok(found),
            Err(e) => return Err(e.into()),
        };
        loop {
            found.insert(info.Address.Anonymous.ullLong, device_name(&info.szName));
            match BluetoothFindNextDevice(*handle, &mut info) {
                Ok(()) => (),
                Err(e) if end_of_list(&e) => break,
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(found)
}

fn end_of_list(e: &Error) -> bool {
    e.code() == ERROR_NO_MORE_ITEMS.to_hresult() || e.code() == ERROR_NOT_FOUND.to_hresult()
}

fn sink_address(id: &str) -> Option<u64> {
    let id = id.to_ascii_lowercase();
    let (_, tail) = id.split_once(AUDIO_SINK)?;
    // The final component of the Bluetooth instance ID contains the radio address.
    let instance = tail.split('#').nth(1)?;
    let address = instance.rsplit_once('&')?.1.split_once('_')?.0;
    if address.len() != 12 || !address.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(address, 16).ok()
}

fn adapter_id(endpoint: &IMMDevice) -> WinResult<String> {
    unsafe {
        let topology: IDeviceTopology = endpoint.Activate(CLSCTX_ALL, None)?;
        let raw = topology.GetConnector(0)?.GetDeviceIdConnectedTo()?;
        let id = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(id)
    }
}

pub struct Headset {
    pub address: u64,
    pub name: String,
    devices: IMMDeviceEnumerator,
    output: IMMDevice,
    adapter: HSTRING,
}

impl Headset {
    pub fn list() -> Result<Vec<Self>, Status> {
        let mut paired = paired_devices()?;
        let mut headsets = Vec::new();
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let mask = DEVICE_STATE(
                DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_DISABLED.0,
            );
            let list = devices.EnumAudioEndpoints(eRender, mask)?;
            for i in 0..list.GetCount()? {
                // A stale endpoint can disappear while enumerating other devices.
                let Ok(output) = list.Item(i) else { continue };
                let Ok(id) = adapter_id(&output) else {
                    continue;
                };
                let Some(address) = sink_address(&id) else {
                    continue;
                };
                let Some(name) = paired.remove(&address) else {
                    continue;
                };
                headsets.push(Self {
                    address,
                    name,
                    devices: devices.clone(),
                    output,
                    adapter: id.into(),
                });
            }
        }
        headsets.sort_by_cached_key(|d| (d.name.to_lowercase(), d.address));
        Ok(headsets)
    }

    pub fn state(&self) -> Status {
        match unsafe { self.output.GetState() } {
            Ok(DEVICE_STATE_ACTIVE) => Status::Connected,
            Ok(DEVICE_STATE_UNPLUGGED) => Status::Offline,
            Ok(DEVICE_STATE_DISABLED) => Status::Disabled,
            Ok(_) => Status::NoOutput,
            Err(e) => e.into(),
        }
    }

    pub fn reconnect(&self) -> WinResult<()> {
        let mut property = KSIDENTIFIER::default();
        property.Anonymous.Anonymous = KSIDENTIFIER_0_0 {
            Set: KSPROPSETID_BtAudio,
            Id: KSPROPERTY_ONESHOT_RECONNECT.0 as u32,
            Flags: KSPROPERTY_TYPE_GET,
        };
        unsafe {
            let adapter = self.devices.GetDevice(&self.adapter)?;
            let control: IKsControl = adapter.Activate(CLSCTX_ALL, None)?;
            // The driver accepts a request with no payload. GetState confirms the result later.
            control.KsProperty(
                &property,
                size_of::<KSIDENTIFIER>() as u32,
                std::ptr::null_mut(),
                0,
                &mut 0,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stop_at_nul_and_cannot_create_menu_columns() {
        let name = |s: &str| device_name(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(name(" Fans耳机\0stale"), "Fans耳机");
        assert_eq!(name(" X\tY "), "X Y");
    }

    #[test]
    fn selects_only_the_paired_stereo_sink() {
        let id =
            format!(r"{AUDIO_SINK}_localmfg&0002#7&1234&0&00ab11223344_c00000000#{{guid}}\src");
        assert_eq!(sink_address(&id.to_uppercase()), Some(0x00ab11223344));
        assert_eq!(sink_address(&id.replace("110b", "111e")), None);
        assert_eq!(sink_address(&id.replace("bthenum", "usb")), None);
        assert_eq!(sink_address(&id.replace("00ab", "00")), None);
    }
}
