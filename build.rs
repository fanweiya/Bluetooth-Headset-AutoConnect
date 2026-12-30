fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets");
    winresource::WindowsResource::new()
        .set("ProductName", "蓝牙耳机自动连接")
        .set("FileDescription", "蓝牙耳机自动连接")
        .set("OriginalFilename", "BluetoothHeadsetAutoConnect.exe")
        .set_icon("assets/headset.ico")
        .set_icon_with_id("assets/connected.ico", "2")
        .set_icon_with_id("assets/waiting.ico", "3")
        .set_icon_with_id("assets/paused.ico", "4")
        .compile()
}
