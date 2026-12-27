fn main() {
    println!("cargo:rerun-if-changed=assets/kanso.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon_with_id("assets/kanso.ico", "1");
        r.set("ProductName", "Kanso");
        r.set("FileDescription", "Kanso Browser");
        r.compile().expect("resource");
    }
}
