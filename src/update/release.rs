use serde_json::Value;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use super::http;

const PROJECT: &str = "/fanweiya/Bluetooth-Headset-AutoConnect";
const MIRRORS: [&str; 2] = ["gh-proxy.com", "gh-proxy.org"];
const DIRECT: &str = "github.com";
const MAX_SIZE: usize = 32 * 1024 * 1024;
const INVALID: &str = "GitHub 上的版本或文件信息不完整，请稍后重试。";

#[derive(Debug)]
pub(super) struct Release {
    pub version: String,
    size: usize,
    digest: String,
}

fn numbers(version: &str) -> Option<[u16; 3]> {
    let mut parts = version.split('.');
    let mut result = [0; 3];
    for value in &mut result {
        let part = parts.next()?;
        *value = part.parse().ok()?;
        if value.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn asset_path(version: &str) -> String {
    format!("{PROJECT}/releases/download/v{version}/BluetoothHeadsetAutoConnect.exe")
}

pub(super) fn check(current: &str) -> Result<Option<Release>, String> {
    let path = format!("/repos{PROJECT}/releases/latest");
    let json = http::get("api.github.com", &path, 1024 * 1024)
        .map_err(|e| format!("无法查询 GitHub 最新版本，请检查网络后重试。\n{e}"))?;
    let data: Value = serde_json::from_slice(&json).map_err(|_| INVALID)?;
    parse(&data, current).map_err(String::from)
}

fn parse(data: &Value, current: &str) -> Result<Option<Release>, &'static str> {
    if data["draft"] != false || data["prerelease"] != false {
        return Err(INVALID);
    }
    let version = data["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or(INVALID)?;
    if numbers(version).ok_or(INVALID)? <= numbers(current).ok_or(INVALID)? {
        return Ok(None);
    }

    let file = data["assets"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .find(|asset| asset["name"] == "BluetoothHeadsetAutoConnect.exe")
        .ok_or(INVALID)?;
    let size = file["size"].as_u64().ok_or(INVALID)?;
    let digest = file["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .ok_or(INVALID)?;
    if file["state"] != "uploaded"
        || file["browser_download_url"] != format!("https://github.com{}", asset_path(version))
        || !(1..=MAX_SIZE as u64).contains(&size)
        || digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(INVALID);
    }
    Ok(Some(Release {
        version: version.into(),
        size: size as usize,
        digest: digest.into(),
    }))
}

impl Release {
    pub fn download(&self, accelerated: bool) -> Result<Vec<u8>, String> {
        self.fetch(accelerated, http::get)
    }

    fn fetch(
        &self,
        accelerated: bool,
        mut get: impl FnMut(&str, &str, usize) -> windows::core::Result<Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        let path = asset_path(&self.version);
        let via_proxy = format!("/https://{DIRECT}{path}");
        let mut errors = Vec::new();
        // Only public assets go through mirrors. The digest comes directly from GitHub.
        let mirrors = if accelerated { &MIRRORS[..] } else { &[] };
        for host in mirrors.iter().copied().chain([DIRECT]) {
            let request = if host == DIRECT { &path } else { &via_proxy };
            let result = get(host, request, self.size)
                .map_err(|e| e.to_string())
                .and_then(|bytes| self.verify(&bytes).map(|_| bytes));
            match result {
                Ok(bytes) => return Ok(bytes),
                Err(error) => errors.push(format!("{host}  {error}")),
            }
        }
        Err(format!(
            "无法获取通过校验的更新，已保留原版本。\n\n{}",
            errors.join("\n")
        ))
    }

    fn verify(&self, bytes: &[u8]) -> Result<(), String> {
        let mut hash = [0; 32];
        unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash).ok() }
            .map_err(|e| format!("无法计算 SHA-256。\n{e}"))?;
        let digest: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        if bytes.len() != self.size || !digest.eq_ignore_ascii_case(&self.digest) {
            return Err("文件大小或 SHA-256 校验失败。".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "tag_name": "v2.10.0", "draft": false, "prerelease": false,
            "assets": [
                {"name": "BluetoothHeadsetAutoConnect.exe.sha256"},
                {"name": "BluetoothHeadsetAutoConnect.exe", "size": 3, "state": "uploaded",
                 "browser_download_url": format!("https://github.com{}", asset_path("2.10.0")),
                 "digest": "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}
            ]
        })
    }

    #[test]
    fn only_newer_stable_versions_qualify() {
        let mut data = sample();
        assert!(parse(&data, "2.9.9").unwrap().is_some());
        assert!(parse(&data, "2.10.0").unwrap().is_none());
        assert!(parse(&data, "3.0.0").unwrap().is_none());
        for tag in [
            "2.10.0",
            "v2.10",
            "v2.10.0-rc",
            "v2.010.0",
            "v2.10.0/..",
            "v65536.0.0",
        ] {
            data["tag_name"] = json!(tag);
            assert!(parse(&data, "2.0.0").is_err());
        }
        for flag in ["draft", "prerelease"] {
            let mut data = sample();
            data[flag] = json!(true);
            assert!(parse(&data, "2.0.0").is_err());
        }
    }

    #[test]
    fn rejects_unexpected_sources_and_incomplete_assets() {
        for (key, value) in [
            ("size", json!(0)),
            ("size", json!(MAX_SIZE + 1)),
            ("state", json!("open")),
            ("digest", Value::Null),
            ("digest", json!(format!("sha256:{}", "z".repeat(64)))),
            ("name", json!("Other.exe")),
            (
                "browser_download_url",
                json!("https://example.com/BluetoothHeadsetAutoConnect.exe"),
            ),
        ] {
            let mut data = sample();
            data["assets"][1][key] = value;
            assert!(parse(&data, "2.0.0").is_err());
        }
    }

    #[test]
    fn checksum_rejects_corruption_and_truncation() {
        let release = parse(&sample(), "2.0.0").unwrap().unwrap();
        release.verify(b"abc").unwrap();
        assert!(release.verify(b"abd").is_err());
        assert!(release.verify(b"ab").is_err());
    }

    #[test]
    fn mirrors_are_optional_and_bad_files_are_never_accepted() {
        let release = parse(&sample(), "2.0.0").unwrap().unwrap();
        let path = asset_path(&release.version);
        let mut called = Vec::new();
        let bytes = release
            .fetch(true, |host, url, limit| {
                assert_eq!(limit, 3);
                called.push(host.to_string());
                if host == DIRECT {
                    assert_eq!(url, path);
                    return Ok(b"abc".to_vec());
                }
                assert_eq!(url, format!("/https://github.com{path}"));
                if host == MIRRORS[0] {
                    return Err(windows::core::Error::from_hresult(
                        windows::Win32::Foundation::E_FAIL,
                    ));
                }
                Ok(b"bad".to_vec())
            })
            .unwrap();
        assert_eq!(bytes, b"abc");
        assert_eq!(called, ["gh-proxy.com", "gh-proxy.org", "github.com"]);
        assert!(
            release
                .fetch(false, |host, _, _| {
                    assert_eq!(host, DIRECT);
                    Ok(b"bad".to_vec())
                })
                .is_err()
        );
    }

    #[test]
    fn valid_mirror_stops_retrying() {
        let release = parse(&sample(), "2.0.0").unwrap().unwrap();
        let mut attempts = 0;
        release
            .fetch(true, |host, _, _| {
                attempts += 1;
                assert_eq!(host, MIRRORS[0]);
                Ok(b"abc".to_vec())
            })
            .unwrap();
        assert_eq!(attempts, 1);
    }

    #[test]
    #[ignore = "Requires the public GitHub release"]
    fn verify_published_release() {
        let release = check("0.0.0").unwrap().unwrap();
        let bytes = release.download(false).unwrap();
        assert!(bytes.starts_with(b"MZ"));
        println!(
            "Verified BluetoothHeadsetAutoConnect v{} ({} bytes, SHA-256 {})",
            release.version,
            bytes.len(),
            release.digest
        );
    }

    #[test]
    #[ignore = "Requires the public release and access to each mirror"]
    fn verify_published_mirrors() {
        let release = check("0.0.0").unwrap().unwrap();
        let path = format!("/https://github.com{}", asset_path(&release.version));
        let mut failed = Vec::new();
        for host in MIRRORS {
            let result = http::get(host, &path, release.size)
                .map_err(|e| e.to_string())
                .and_then(|bytes| release.verify(&bytes));
            println!("{host} {result:?}");
            if result.is_err() {
                failed.push(host);
            }
        }
        assert!(failed.is_empty(), "Unavailable mirrors: {failed:?}");
    }
}
