fn main() {
    println!("cargo:rerun-if-changed=metal.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("metal.ico")
            .set("ProductName", "Metal")
            .set("FileDescription", "Metal Replay")
            .compile()
            .unwrap();
    }
}
