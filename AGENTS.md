# AGENTS.md — Bluetooth-Headset-AutoConnect 决策原则

Rust Windows 托盘工具：勾选常用蓝牙耳机后，在耳机可用时自动重连 A2DP 立体声通道，支持多选、登录自启和程序更新。冲突时按序号裁决，数字小者优先。

## 原则（带优先级）

1. **不打扰用户优先于连接速度**：启动检查更新失败不弹窗；取消勾选、暂停和退出不主动断开现有连接；不改 Windows 默认输出、音量和免提设置。
2. **更新校验不可降级**：安装前核对文件大小、GitHub 提供的 SHA-256 和 Windows 文件版本，全部通过才替换并重启；保留旧版本备份，新进程启动失败尝试恢复原文件。
3. **用户选择必须被记住**：勾选状态立即保存，全部取消也保存；新配对耳机默认不勾选；按蓝牙地址识别设备，改名不丢选择。
4. **隐私不出本机**：耳机名称和地址不随更新请求上传；加速下载只把公开版本文件地址交给代理线路，关闭加速后不请求代理。
5. **重试克制且错开**：约每 2 秒检查播放状态、每 20 秒刷新列表、断开后每副耳机通常每 10 秒重试，多副耳机请求错开，不对蓝牙栈造成突发压力。

## 构建与验证

Windows x64，Rust 稳定版 MSVC 工具链加 Visual Studio C++ 桌面开发工具和 Windows SDK。按 README 先设置 `CARGO_ENCODED_RUSTFLAGS`（静态 CRT、路径重映射、可复现链接），再运行：

```powershell
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

输出 `target\release\BluetoothHeadsetAutoConnect.exe`。发布流程见 README「开发与发布」：推版本标签后手动触发 Actions 工作流，只推标签不发布。

**CI 状态（仅手动发布，无 push CI）**：本仓唯一工作流 release.yml 只在 workflow_dispatch 手动触发时跑（输入已推送的正式版本标签），push / PR 不触发任何 CI；GitHub Actions 为 $0 budget 时手动发布也可能被计费拒绝，发布前先确认。日常验证以本地 fmt/clippy/test/build 为准（见上）。

## 成功标准

已定节奏：状态检查约 2 秒、列表刷新约 20 秒、单耳机重试约 10 秒。

待测（无实测依据，不编造目标值）：重连成功率、耳机开机到出声的时延基线。补测时记录耳机型号、适配器和驱动版本后再定护栏线。
