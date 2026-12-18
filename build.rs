fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/vrc-icon.ico");
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/vrc-icon.ico");
        res.set("ProductName", "Vrc");
        res.set("FileDescription", "Vrc - VALORANT Rank Companion");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed Windows icon: {err}");
        }
    }
}
