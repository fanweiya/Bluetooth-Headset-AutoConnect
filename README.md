# FansTray 2.0

在 Windows 托盘中勾选需要自动连接的蓝牙耳机。支持多选，按设备分别重试。可执行文件包含所需图标，运行时无需安装 Rust 或其他后台服务。

## 选择耳机

1. 在 Windows 中配对耳机并打开蓝牙。
2. 右击任务栏右下角的耳机图标。若图标被折叠，先点向上的小箭头。
3. 在 **自动连接耳机（可多选）** 下点击耳机名称。左边的对勾表示启用自动连接，右边显示当前连接状态。可连续勾选多副，点击菜单外部或按 Esc 收起菜单。
4. 要停止自动连接某一副耳机，再点一次取消勾选。每次更改立即保存，全部取消也会记住。取消勾选、暂停和退出都不会主动断开现有连接。

首次升级会沿用原先唯一的「fans耳机」。其他耳机由你勾选。新配对的立体声设备会自动加入列表，默认不勾选。改名后仍按蓝牙地址识别，同名耳机会附加地址以便区分。

**多选控制的是各副耳机的自动连接。** 程序保留 Windows 的播放输出、音量和免提设置。多选不会把同一段声音复制到多副耳机。

## 菜单和状态

| 菜单项 | 用途 |
| --- | --- |
| 立即连接已选耳机 | 立即重新检查，对尚未连接的所选耳机依次发起请求 |
| 刷新耳机列表 | 立即更新已配对的立体声设备列表 |
| 暂停自动连接 | 临时停止所有自动重试，仍可修改勾选项。点击恢复或重新启动程序即可继续 |
| 开机自启 | 勾选后，在当前用户登录 Windows 时启动 |
| 蓝牙设置、声音设置 | 查看配对状态和当前播放输出 |
| 退出 | 正常结束本次监控，保留选择和自启设置 |

绿色对勾表示至少一副已选耳机的立体声通道已连接。黄色时钟表示正在检查或等待连接。灰色暂停表示已暂停或没有勾选。悬停可查看摘要，右击可查看每一副耳机的状态。

程序约每 2 秒检查播放状态，每 20 秒自动刷新列表。断开后，每副已选耳机通常每 10 秒重试一次。多副耳机需要连接时会错开请求。连接所需时间还取决于耳机开机速度、蓝牙适配器和驱动。

## 常见情况

- **想切换到手机**时，先取消这副耳机的勾选或暂停自动连接，再断开电脑上的连接。
- **列表里没有耳机**时，确认已经在 Windows 配对，点击「刷新耳机列表」。本版本识别经典蓝牙立体声播放通道（A2DP），不处理仅支持 LE Audio 的设备或只有免提通道的设备。
- **一直在重试**时，检查耳机电量、距离、是否被其他设备占用，以及 Windows 是否已启用蓝牙和立体声播放设备。
- **显示已连接却听不到声音**时，打开「声音设置」，将输出选为要使用的耳机。可同时连接的数量由系统及蓝牙硬件决定。

## 安装与移除

本机的运行副本位于 `%LOCALAPPDATA%\Programs\FansTray\FansTray.exe`。退出后可按 Win + R，粘贴这个路径并回车。程序只运行一个实例，无需管理员权限。

换电脑时，将 FansTray.exe 放到固定目录，双击运行，右击托盘图标选择耳机并勾选「开机自启」。若要移动程序，先取消自启，移动后再重新勾选。首次启动也可执行 `.\FansTray.exe --enable-startup`。

自启项保存在当前用户的 [Windows Run 注册表项](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)，值名为 FansTray。勾选的蓝牙地址保存在 HKCU\Software\FansTray 的 AutoConnect 值，仅存于本机。移除时可以先取消所有勾选以清空地址，取消开机自启，选择退出，最后删除程序文件。

## 从源码编译

使用 Windows x64、Rust 稳定版 MSVC 工具链、Visual Studio C++ 桌面开发工具和 Windows SDK。在包含 Cargo.toml 的目录打开 PowerShell，运行以下命令。

```powershell
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo test --release --locked
cargo build --release --locked
```

编译结果在 target\release\FansTray.exe。

- src/audio.rs 枚举已认证的蓝牙设备，按地址匹配 A2DP 播放端点。通过 [KSPROPERTY_ONESHOT_RECONNECT](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/ksproperty-oneshot-reconnect) 请求重连，再读取 [Core Audio 端点状态](https://learn.microsoft.com/en-us/windows/win32/coreaudio/device-state-xxx-constants) 确认结果。
- src/monitor.rs 独立记录每个设备的重试时间，在工作线程中处理连接请求。
- src/selection.rs 和 src/startup.rs 管理当前账户的耳机选择及自启项。
- src/menu.rs 和 src/tray.rs 管理原生多选菜单、托盘图标及退出时的资源释放。
