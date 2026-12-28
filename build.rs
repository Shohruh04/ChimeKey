fn main() {
    println!("cargo:rerun-if-changed=assets/chimekey.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/chimekey.ico")
            .set("ProductName", "ChimeKey")
            .set("FileDescription", "ChimeKey voice typing and meeting notes")
            .set("OriginalFilename", "ChimeKey.exe")
            .compile()
            .expect("The Windows SDK resource compiler is required");
    }
}
