use windows::Win32::Foundation::E_INVALIDARG;
use windows::core::{Error, Result};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "FansTray";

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
