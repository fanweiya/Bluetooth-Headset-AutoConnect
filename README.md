# 蓝牙耳机自动连接

每次拿出耳机都要打开 Windows 设置点「连接」？勾选常用耳机后，这个托盘小工具会在耳机可用时自动尝试重连。支持多选、登录自启和程序更新。

**[下载 Windows x64 版](https://github.com/fanweiya/Bluetooth-Headset-AutoConnect/releases/latest/download/BluetoothHeadsetAutoConnect.exe)**　·　[查看发布记录](https://github.com/fanweiya/Bluetooth-Headset-AutoConnect/releases)　·　[反馈问题](https://github.com/fanweiya/Bluetooth-Headset-AutoConnect/issues)

## 开始使用

1. 在 Windows 10 或 11 中打开蓝牙，先配对一次耳机。
2. 把 `BluetoothHeadsetAutoConnect.exe` 放到固定、可写的文件夹，双击运行。无需管理员权限，也不用安装 Rust。
3. 右击任务栏右下角的耳机图标。找不到图标时，先点托盘向上的小箭头。
4. 在 **自动连接耳机（可多选）** 下勾选常用耳机。菜单会保持展开，可连续选择，点击外部或按 Esc 收起。
5. 勾选 **开机自启**，下次登录 Windows 时自动运行。

勾选状态会立即保存，全部取消也会记住。新配对的耳机默认不勾选。改名后仍按蓝牙地址识别，同名设备会显示地址以便区分。取消勾选、暂停和退出都不会主动断开现有连接。

## 托盘操作

| 菜单项 | 用途 |
| --- | --- |
| 立即连接已选耳机 | 立刻检查，对尚未连接的耳机依次发出重连请求 |
| 刷新耳机列表 | 重新查找已配对的立体声设备 |
| 暂停自动连接 | 暂停所有重试，保留勾选。恢复或重新启动后继续 |
| 开机自启 | 控制当前账户登录时是否启动 |
| 蓝牙设置、声音设置 | 查看设备和当前播放输出 |
| 检查更新 | 显示当前版本，检查稳定版并在安装前询问 |
| 启动时检查更新 | 默认开启。启动时静默检查，有新版本时在托盘提示和菜单中显示 |
| 加速下载更新 | 默认开启。关闭后仅从 GitHub 直连下载 |
| GitHub 项目主页 | 打开源码、发布记录和问题反馈入口 |
| 退出 | 正常结束本次监控，保留勾选和自启设置 |

图标上的绿色对勾表示至少一副已选耳机已连接立体声通道。黄色时钟表示正在等待或重试，灰色暂停表示已暂停或没有勾选。悬停可查看摘要，右击可查看每副耳机的状态。

程序约每 2 秒检查播放状态，每 20 秒刷新列表。断开后，每副耳机通常每 10 秒重试一次，多副耳机的请求会错开。连接速度也受耳机开机时间、蓝牙适配器和驱动影响。

## 更新与隐私

- 程序直接从 [GitHub Releases](https://github.com/fanweiya/Bluetooth-Headset-AutoConnect/releases/latest) 查询稳定版及 SHA-256。只有确认安装后才下载。启动检查失败时不会弹窗打扰，之后可手动重试。
- 开启加速时，只将公开的版本文件下载地址交给 [gh-proxy.com](https://gh-proxy.com/) 和 [gh-proxy.org](https://gh-proxy.org/)，按此顺序尝试。下载超时、失败或校验不符时自动换线，最后直连 GitHub。关闭加速后不会请求这两条线路。
- 安装前核对文件大小、GitHub 提供的 SHA-256 和 Windows 文件版本。校验通过才替换并重启。旧版本留在同一目录的 `.v版本号.bak` 文件中。如果新进程无法启动，程序会尝试恢复原文件。
- 耳机名称和地址不会随更新请求上传。蓝牙地址及更新选项保存在当前用户的 `HKCU\Software\FansTray`，沿用旧版位置以保留选择。自启项位于 [Windows Run](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)，值名为「蓝牙耳机自动连接」。
- 从旧版 FansTray 升级时，先退出旧版，再运行新版。旧版默认安装位置对应的自启项会迁移，已有的多选设置继续生效。卸载时先取消开机自启和耳机勾选，选择退出，再删除程序及更新备份。

## 常见问题

**想把耳机连到手机上？** 先取消勾选这副耳机或暂停自动连接，再断开电脑上的连接。

**列表里没有耳机？** 确认已在 Windows 中配对，再点「刷新耳机列表」。目前支持经典蓝牙立体声播放通道（A2DP），仅支持 LE Audio 或只有免提通道的设备不会列出。

**一直在重试？** 检查耳机电量、距离和其他设备是否占用连接，再确认 Windows 已启用蓝牙及立体声播放设备。

**显示已连接却没有声音？** 在「声音设置」中选择播放输出。程序保留 Windows 的默认输出、音量和免提设置。多选用于管理各副耳机的连接，不会把同一段声音同时播放到多副耳机。

**更新失败？** 检查能否访问 GitHub，或切换「加速下载更新」后重试。如果程序目录只读，请退出后移到可写目录，重新勾选自启。同名的旧备份不会被覆盖。

## 开发与发布

需要 Windows x64、Rust 稳定版 MSVC 工具链、Visual Studio C++ 桌面开发工具和 Windows SDK。在源码目录运行以下命令。

```powershell
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$PWD=src"
    '-Clink-arg=/Brepro'
) -join [char]31
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

输出文件为 `target\release\BluetoothHeadsetAutoConnect.exe`。程序支持 `--enable-startup` 在启动时启用自启，`--check-update` 在启动时显示更新检查结果，`--exit` 请求当前实例正常退出。

发布时更新 `Cargo.toml`、`Cargo.lock` 和 [更新记录](CHANGELOG.md)，完成上面的检查后提交。推送与文件版本一致的 `v主版本.次版本.修订号` 标签，然后在 [Actions → 发布 Windows 版](https://github.com/fanweiya/Bluetooth-Headset-AutoConnect/actions/workflows/release.yml) 中点击 **Run workflow**，选择 `main` 并填写标签。工作流会验证版本、运行测试、编译并发布 EXE 和校验文件。只推送标签不会发布更新。

勾选 `verify_only` 可以只测试打包。常规检查和正式打包优先使用 GitHub 托管 Windows，仅在 GitHub 明确提示额度耗尽且任务尚未启动时，才允许 240 的专用 Runner 构建。spending limit/budget 耗尽属额度耗尽、切 240；付款失败/卡异常不切；判定失败/超时默认 route=hosted，不挂发布链。拉取请求始终在 GitHub 上运行。发布权限只授予独立的 GitHub 托管发布任务。

发布后，核对正式 Release 中的 `BluetoothHeadsetAutoConnect.exe` 和同名 `.sha256` 校验文件，再运行以下命令验证下载。

```powershell
cargo test --release --locked verify_published -- --ignored --nocapture
```

- `src/audio.rs` 按蓝牙地址匹配 A2DP 播放端点，使用 [KSPROPERTY_ONESHOT_RECONNECT](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/ksproperty-oneshot-reconnect) 请求重连，再读取 [Core Audio 端点状态](https://learn.microsoft.com/en-us/windows/win32/coreaudio/device-state-xxx-constants) 确认结果。
- `src/monitor.rs` 管理独立的重试时机，`src/selection.rs` 与 `src/startup.rs` 保存设置。
- `src/menu.rs` 和 `src/tray.rs` 管理原生多选菜单、图标和退出流程。
- `src/update/` 负责版本检查、下载、校验、替换与失败恢复。

第三方组件的许可见 [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)。
