fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Rustydex — Rusty Convert");
        res.set("FileDescription", "Ultra fast Rust drag-and-drop converter");
        let _ = res.compile();
    }
}
