fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets");
    winresource::WindowsResource::new()
        .set("ProductName", "FansTray")
        .set("FileDescription", "FansTray 蓝牙耳机自动连接")
        .set("OriginalFilename", "FansTray.exe")
        .set_icon("assets/fans.ico")
        .set_icon_with_id("assets/connected.ico", "2")
        .set_icon_with_id("assets/waiting.ico", "3")
        .set_icon_with_id("assets/paused.ico", "4")
        .compile()
}
