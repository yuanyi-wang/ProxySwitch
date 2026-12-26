fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=app.manifest");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico");
    res.set_manifest_file("app.manifest");
    res.set("ProductName", "ProxySwitch");
    res.set(
        "FileDescription",
        "ProxySwitch - Wi-Fi aware system proxy switcher",
    );
    res.set("CompanyName", "ProxySwitch");
    res.set(
        "LegalCopyright",
        "Copyright (c) 2026 ProxySwitch contributors",
    );
    res.set("OriginalFilename", "proxyswitch.exe");
    res.set("InternalName", "proxyswitch");
    res.set("FileVersion", "0.2.0.0");
    res.set("ProductVersion", "0.2.0");
    if let Err(err) = res.compile() {
        // Resource embedding is a packaging nicety. Keep the build usable on machines
        // without rc.exe / Windows SDK tools by failing only when explicitly required.
        if std::env::var("PROXYSWITCH_REQUIRE_RESOURCES").is_ok() {
            panic!("failed to embed Windows resources: {err}");
        }
        println!("cargo:warning=failed to embed Windows resources: {err}");
    }
}
