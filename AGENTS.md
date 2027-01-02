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

## CI 与发布

- 开工前核对本地改动和其他维护者的工作，以 `origin/main` 为开发基线。发布前核对 Cargo 版本、更新日志、CI、已有标签和 Release，避免重复发布。说明或维护工具变更无需创建应用版本。
- `ci.yml` 和 `release.yml` 优先使用 GitHub 托管 Windows。仅当同一次运行明确提示额度耗尽、尚未分配 Runner 且未执行任何步骤时，才允许 `ci240-winpub-bt` 测试和构建。拉取请求、付款失败/卡异常、超时、取消、编译或测试失败均不得切换（spending limit/budget 耗尽属额度耗尽、切 240；付款失败/卡异常不切；判定失败/超时默认 route=hosted，不挂发布链）。240 不接收发布写权限。
- 从 `main` 手动运行 `release.yml`，填写已推送并与源码版本匹配的 `tag`。试包务必设置 `verify_only=true`。正式发布使用 `verify_only=false`，由独立的 GitHub 托管任务上传 EXE 和校验文件。按本项目规则检查版本、大小和 SHA-256，无需配置其他项目的签名密钥。
- 仅向 GitHub Releases 发布。下载支持 GitHub 直连、`gh-proxy.com` 和 `gh-proxy.org`，不向 R2 上传。打包其他产品时单独核验被 Git 忽略的 EXE，保留历史原件并排除旧版。

## 成功标准

已定节奏：状态检查约 2 秒、列表刷新约 20 秒、单耳机重试约 10 秒。

待测（无实测依据，不编造目标值）：重连成功率、耳机开机到出声的时延基线。补测时记录耳机型号、适配器和驱动版本后再定护栏线。
