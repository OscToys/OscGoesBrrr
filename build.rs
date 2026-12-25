fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/macos/quit.m");
        cc::Build::new()
            .file("src/macos/quit.m")
            .flag("-fobjc-arc")
            .compile("ogb_quit");
    }
    #[cfg(windows)]
    {
        use winresource::VersionInfo;

        const ICON: &str = "assets/icons/ogb-logo.ico";
        println!("cargo:rerun-if-changed={ICON}");
        println!("cargo:rerun-if-env-changed=OGB_RELEASE_VERSION");
        let version = std::env::var("OGB_RELEASE_VERSION")
            .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
        // NSIS likewise uses major.minor.patch.0 for the numeric resource.
        let (core, _) = version.split_once('-').unwrap_or((&version, ""));
        let parts: Vec<_> = core
            .split('.')
            .map(|n| n.parse::<u16>().expect("Windows version component"))
            .collect();
        let [major, minor, patch] = parts[..] else {
            panic!("Expected major.minor.patch");
        };
        let numeric = u64::from(major) << 48 | u64::from(minor) << 32 | u64::from(patch) << 16;
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .set("FileVersion", &version)
            .set("ProductVersion", &version)
            .set_version_info(VersionInfo::FILEVERSION, numeric)
            .set_version_info(VersionInfo::PRODUCTVERSION, numeric)
            .set("ProductName", "OscGoesBrrr")
            .set("FileDescription", "OscGoesBrrr")
            .compile()
            .unwrap();
    }
}
