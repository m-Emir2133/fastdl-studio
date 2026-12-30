fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        let ico_path = "assets/fastdl_black_v31.ico";
        if std::path::Path::new(ico_path).exists() {
            res.set_icon(ico_path);
        }
        res.set("ProductName", "FastDL Studio");
        res.set("FileDescription", "FastDL Studio - Rust İndirme Yöneticisi");
        res.set("ProductVersion", "3.1.1");
        res.set("FileVersion", "3.1.1");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres failed: {}", e);
        }
    }
}
