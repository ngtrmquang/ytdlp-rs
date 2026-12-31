fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "ytdlp-rs");
            res.set("FileDescription", "ytdlp-rs — Lightweight Media Downloader");
            if let Err(err) = res.compile() {
                println!("cargo:warning=Windows icon resource skipped: {err}");
            }
        }
    }
}
