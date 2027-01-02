use std::collections::BTreeSet;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::core::Result;
use windows_registry::CURRENT_USER;

use crate::monitor::Device;

pub type Selection = BTreeSet<u64>;
const KEY: &str = r"Software\FansTray";
const VALUE: &str = "AutoConnect";

pub fn load() -> Result<Option<Selection>> {
    match CURRENT_USER.open(KEY).and_then(|key| key.get_string(VALUE)) {
        Ok(text) => Ok(Some(decode(&text))),
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn save(selected: &Selection) -> Result<()> {
    CURRENT_USER
        .create(KEY)?
        .set_string(VALUE, encode(selected))
}

fn encode(selected: &Selection) -> String {
    selected
        .iter()
        .map(|id| format!("{id:012X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode(value: &str) -> Selection {
    value
        .split_ascii_whitespace()
        .filter(|s| s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .filter_map(|s| u64::from_str_radix(s, 16).ok())
        .collect()
}

// Only a missing preference is eligible for migration. An empty saved list is intentional.
//
// Retirement condition (not yet met; current version is 2.1.1): this migration
// shipped in 2.0.0 for users upgrading from the pre-selection release, and
// there is no telemetry to measure how many installs have migrated. Delete
// legacy(), its call site in tray.rs, and the
// migration_only_accepts_a_unique_previous_name test in the same change that
// bumps Cargo.toml to 3.0.0 for release -- i.e. keep it for the whole 2.x
// line, and do not carry it into 3.x. Anyone jumping straight from a
// pre-2.0 install to 3.0.0 then starts with an empty selection and picks
// devices manually, which is the accepted cost of retiring it.
pub fn legacy(devices: &[Device]) -> Selection {
    let mut matches = devices
        .iter()
        .filter(|d| d.name.eq_ignore_ascii_case("fans耳机"));
    match (matches.next(), matches.next()) {
        (Some(device), None) => Selection::from([device.address]),
        _ => Selection::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Status;

    #[test]
    fn persists_empty_and_multiple_selections() {
        for ids in [
            Selection::new(),
            Selection::from([0x00aabbccdd00, 0x1234abcd5678]),
        ] {
            assert_eq!(decode(&encode(&ids)), ids);
        }
        assert_eq!(
            decode("bad 112233445566 112233445566"),
            Selection::from([0x112233445566])
        );
    }

    #[test]
    fn registry_reopen_preserves_empty_and_multiple_selections() -> Result<()> {
        // Dropping this transaction rolls back the test key and leaves user settings alone.
        let transaction = windows_registry::Transaction::new()?;
        let path = format!(r"Software\FansTray\Test-{}", std::process::id());
        for expected in [Selection::from([1, 2, 3]), Selection::new()] {
            CURRENT_USER
                .options()
                .transaction(&transaction)
                .create()
                .write()
                .open(&path)?
                .set_string(VALUE, encode(&expected))?;
            let text = CURRENT_USER
                .options()
                .transaction(&transaction)
                .read()
                .open(&path)?
                .get_string(VALUE)?;
            assert_eq!(decode(&text), expected);
        }
        Ok(())
    }

    #[test]
    fn migration_only_accepts_a_unique_previous_name() {
        let entry = |address, name: &str| Device {
            address,
            name: name.into(),
            status: Status::Offline,
        };
        let mut items = vec![entry(1, "FANS耳机"), entry(2, "GT27")];
        assert_eq!(legacy(&items), Selection::from([1]));
        items.push(entry(3, "fans耳机"));
        assert!(legacy(&items).is_empty());
    }
}
