use windows::Win32::Foundation::E_INVALIDARG;
use windows::core::{Error, Result};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "蓝牙耳机自动连接";
const PREVIOUS: &str = "FansTray";

fn command() -> Result<String> {
    let exe = std::env::current_exe()?;
    let path = exe
        .to_str()
        .ok_or_else(|| Error::from_hresult(E_INVALIDARG))?;
    let quoted = format!("\"{path}\"");
    if quoted.encode_utf16().count() > 260 {
        return Err(Error::new(E_INVALIDARG, "程序路径过长，请移到较短的路径。"));
    }
    Ok(quoted)
}

pub fn enabled() -> bool {
    let Ok(expected) = command() else {
        return false;
    };
    CURRENT_USER
        .open(RUN)
        .and_then(|key| key.get_string(VALUE))
        .is_ok_and(|registered| registered.eq_ignore_ascii_case(&expected))
}

// Only migrate the old entry if it points to our previous installation.
pub fn migrate() -> Result<bool> {
    let Some(root) = std::env::var_os("LOCALAPPDATA") else {
        return Ok(false);
    };
    let previous = std::path::PathBuf::from(root).join(r"Programs\FansTray\FansTray.exe");
    let Ok(registered) = CURRENT_USER
        .open(RUN)
        .and_then(|key| key.get_string(PREVIOUS))
    else {
        return Ok(false);
    };
    if !registered.eq_ignore_ascii_case(&format!("\"{}\"", previous.display())) {
        return Ok(false);
    }
    set_enabled(true)?;
    CURRENT_USER.create(RUN)?.remove_value(PREVIOUS)?;
    Ok(true)
}

pub fn set_enabled(enable: bool) -> Result<()> {
    let key = CURRENT_USER.create(RUN)?;
    if enable {
        key.set_string(VALUE, command()?)
    } else if enabled() {
        key.remove_value(VALUE)
    } else {
        Ok(())
    }
}
