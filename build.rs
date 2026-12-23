fn main() {
    #[cfg(windows)]
    {
        const ICON: &str = "assets/icons/ogb-logo.ico";
        println!("cargo:rerun-if-changed={ICON}");
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .set("ProductName", "OscGoesBrrr")
            .set("FileDescription", "OscGoesBrrr")
            .compile()
            .unwrap();
    }
}
