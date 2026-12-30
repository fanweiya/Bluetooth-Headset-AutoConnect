use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;

use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, MoveFileW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows::core::{HSTRING, w};

use super::VERSION;

pub(super) fn install(bytes: &[u8], version: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    replace(&exe, bytes, version, |path| {
        Command::new(path).arg("--after-update").spawn().map(|_| ())
    })
    .map_err(|e| format!("无法安装更新。\n{e}"))
}

fn file_version(path: &Path) -> io::Result<String> {
    let name = HSTRING::from(path.as_os_str());
    let invalid = || io::Error::other("无法识别下载文件的版本。");
    unsafe {
        let len = GetFileVersionInfoSizeW(&name, None);
        if len == 0 || len > 1024 * 1024 {
            return Err(invalid());
        }
        let mut buffer = vec![0u8; len as usize];
        GetFileVersionInfoW(&name, None, len, buffer.as_mut_ptr().cast())?;
        let mut block = ptr::null_mut();
        let mut size = 0;
        if !VerQueryValueW(buffer.as_ptr().cast(), w!("\\"), &mut block, &mut size).as_bool()
            || block.is_null()
            || (size as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return Err(invalid());
        }
        let info = block.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let hi = info.dwFileVersionMS;
        let lo = info.dwFileVersionLS;
        if info.dwSignature != 0xFEEF04BD || lo & 0xffff != 0 {
            return Err(invalid());
        }
        Ok(format!("{}.{}.{}", hi >> 16, hi & 0xffff, lo >> 16))
    }
}

// MoveFileW refuses to overwrite an existing file, including an older backup.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    unsafe {
        MoveFileW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
        )?;
    }
    Ok(())
}

fn backup_path(exe: &Path) -> PathBuf {
    exe.with_extension(format!("v{VERSION}.bak"))
}

fn replace(
    exe: &Path,
    bytes: &[u8],
    version: &str,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let backup = backup_path(exe);
    let staged = exe.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::create_new(&staged)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if file_version(&staged)? != version {
            return Err(io::Error::other("文件版本与发布标签不符，已取消更新。"));
        }
        // Windows allows renaming the running image on the same volume.
        move_file(exe, &backup)?;
        if let Err(error) = move_file(&staged, exe) {
            restore(&backup, exe)?;
            return Err(error);
        }
        if let Err(error) = launch(exe) {
            move_file(exe, &staged)?;
            restore(&backup, exe)?;
            return Err(error);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

fn restore(backup: &Path, exe: &Path) -> io::Result<()> {
    move_file(backup, exe).map_err(|e| {
        io::Error::other(format!(
            "请退出程序后从 {} 手动恢复。\n{e}",
            backup.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!(
            "HeadsetAutoConnect-test-{name}-{}",
            std::process::id()
        ));
        fs::create_dir(&dir)?;
        Ok(dir.join("BluetoothHeadsetAutoConnect.exe"))
    }

    #[test]
    fn failed_update_leaves_original_intact() -> io::Result<()> {
        let exe = fixture("rollback")?;
        let bytes = fs::read(std::env::current_exe()?)?;
        fs::write(&exe, b"original")?;
        assert!(replace(&exe, b"invalid file", VERSION, |_| unreachable!()).is_err());
        assert!(replace(&exe, &bytes, "0.0.0", |_| unreachable!()).is_err());
        let error = replace(&exe, &bytes, VERSION, |_| {
            Err(io::Error::other("launch failed"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "launch failed");
        assert_eq!(fs::read(&exe)?, b"original");
        let backup = backup_path(&exe);
        fs::write(&backup, b"previous")?;
        assert!(replace(&exe, &bytes, VERSION, |_| unreachable!()).is_err());
        assert_eq!(fs::read(&backup)?, b"previous");
        assert_eq!(fs::read(&exe)?, b"original");
        fs::remove_file(backup)?;
        fs::remove_file(&exe)?;
        fs::remove_dir(exe.parent().unwrap())
    }

    #[test]
    fn replace_running_copy_and_start_new_process() -> io::Result<()> {
        let me = std::env::current_exe()?;
        let exe = fixture("running")?;
        fs::copy(&me, &exe)?;
        let status = Command::new(&exe)
            .args([
                "--ignored",
                "--exact",
                "update::install::tests::replacement_child",
            ])
            .status()?;
        assert!(status.success());
        let backup = backup_path(&exe);
        assert_eq!(fs::read(&backup)?, fs::read(&exe)?);
        fs::remove_file(backup)?;
        fs::remove_file(&exe)?;
        fs::remove_dir(exe.parent().unwrap())
    }

    #[test]
    #[ignore = "Launched by the parent test in its own temporary directory"]
    fn replacement_child() -> io::Result<()> {
        let me = std::env::current_exe()?;
        if me.file_name().unwrap() != "BluetoothHeadsetAutoConnect.exe"
            || !me
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("HeadsetAutoConnect-test-running-")
        {
            return Ok(());
        }
        replace(&me, &fs::read(&me)?, VERSION, |path| {
            let output = Command::new(path).arg("--list").output()?;
            assert!(output.status.success());
            Ok(())
        })
    }
}
