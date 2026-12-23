//! Stage a complete app beside the current bundle, so renames stay on one volume.
use std::path::{Path, PathBuf};

pub(super) fn key(arch: &str, rosetta: bool) -> Option<&'static str> {
    match (arch, rosetta) {
        ("aarch64", _) | ("x86_64", true) => Some("macArm64Zip"),
        ("x86_64", false) => Some("macX64Zip"),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub(super) fn translated() -> bool {
    cfg!(target_arch = "x86_64")
        && std::process::Command::new("/usr/sbin/sysctl")
            .args(["-in", "sysctl.proc_translated"])
            .output()
            .is_ok_and(|result| result.status.success() && result.stdout.trim_ascii() == b"1")
}

pub(super) fn bundle(exe: &Path) -> Option<PathBuf> {
    let current = exe.parent()?.parent()?.parent()?;
    if !exe.ends_with("Contents/MacOS/OscGoesBrrr")
        || current.extension()? != "app"
        || current
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return None;
    }
    Some(current.to_owned())
}

// Arguments are passed separately, including for renamed apps. Keep the old
// bundle until Launch Services accepts the new one. Leave backups on disk if
// restoring a failed swap itself fails.
const SWAP: &str = r#"
pid=$1
current=$2
stage=$3
opener=$4
tries=0
while kill -0 "$pid" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -lt 300 ] || exit 1
    sleep 0.1
done
mv "$current" "$stage/previous.app" || exit 1
if mv "$stage/unpacked/OscGoesBrrr.app" "$current"; then
    if "$opener" "$current"; then
        rm -rf "$stage"
        exit 0
    fi
    mv "$current" "$stage/failed.app" || exit 1
fi
mv "$stage/previous.app" "$current" || exit 1
"$opener" "$current"
rm -rf "$stage"
exit 1
"#;

#[cfg(target_os = "macos")]
pub(super) use staging::prepare;

#[cfg(target_os = "macos")]
mod staging {
    use super::*;
    use anyhow::{Context, Result, ensure};
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    use tempfile::TempDir;

    pub(crate) struct Staged {
        current: PathBuf,
        stage: TempDir,
    }

    pub(crate) fn prepare(current: PathBuf, archive: &Path) -> Result<Staged> {
        let stage = tempfile::Builder::new()
            .prefix(".ogb-update-")
            .tempdir_in(current.parent().context("Missing app directory")?)?;
        let unpacked = stage.path().join("unpacked");
        ensure!(
            Command::new("/usr/bin/ditto")
                .args(["-x", "-k"])
                .arg(archive)
                .arg(&unpacked)
                .status()?
                .success(),
            "Cannot extract Mac update"
        );
        let app = unpacked.join("OscGoesBrrr.app");
        ensure!(
            app.is_dir() && !app.is_symlink() && app.join("Contents/MacOS/OscGoesBrrr").is_file(),
            "Missing OscGoesBrrr app"
        );
        let id = Command::new("/usr/bin/plutil")
            .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
            .arg(app.join("Contents/Info.plist"))
            .output()?;
        ensure!(
            id.status.success() && id.stdout.trim_ascii() == b"toys.osc.oscgoesbrrr",
            "Unexpected Mac bundle identifier"
        );
        ensure!(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&app)
                .status()?
                .success(),
            "Mac update signature verification failed"
        );
        Ok(Staged { current, stage })
    }

    impl Staged {
        pub(crate) fn install(self) -> Result<()> {
            Command::new("/bin/sh")
                .args(["-c", SWAP, "ogb-update"])
                .arg(std::process::id().to_string())
                .arg(&self.current)
                .arg(self.stage.path())
                .arg("/usr/bin/open")
                .env("PATH", "/usr/bin:/bin")
                .current_dir("/")
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            // The helper now owns both the staged bundle and its cleanup.
            let _ = self.stage.keep();
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn selects_native_architecture_and_requires_an_installed_bundle() {
        assert_eq!(key("x86_64", false), Some("macX64Zip"));
        assert_eq!(key("aarch64", false), Some("macArm64Zip"));
        assert_eq!(key("x86_64", true), Some("macArm64Zip"));
        assert_eq!(key("other", false), None);
        let app = Path::new("/Applications/My OGB.app");
        let exe = "Contents/MacOS/OscGoesBrrr";
        assert_eq!(bundle(&app.join(exe)).as_deref(), Some(app));
        assert!(bundle(&Path::new("/AppTranslocation/x/My.app").join(exe)).is_none());
        assert!(bundle(Path::new("/usr/local/bin/ogb-native")).is_none());
    }

    #[test]
    fn swaps_or_restores_the_entire_bundle() {
        #[cfg(windows)]
        let shell = Path::new(r"C:\Program Files\Git\bin\bash.exe");
        #[cfg(not(windows))]
        let shell = Path::new("/bin/sh");
        if !shell.exists() {
            return;
        }
        for success in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let current = "OGB's $App.app";
            let installed = dir.path().join(current);
            let staged = dir.path().join("stage/unpacked/OscGoesBrrr.app");
            fs::create_dir(&installed).unwrap();
            fs::create_dir_all(&staged).unwrap();
            fs::write(installed.join("version"), "old").unwrap();
            fs::write(staged.join("version"), "new").unwrap();
            let result = Command::new(shell)
                .args(["-c", SWAP, "ogb-update"])
                .arg("2147483647")
                .arg(current)
                .arg("stage")
                .arg(if success { "true" } else { "false" })
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert_eq!(result.status.success(), success, "{result:?}");
            assert_eq!(
                fs::read_to_string(installed.join("version")).unwrap(),
                if success { "new" } else { "old" }
            );
            assert!(!dir.path().join("stage").exists());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn stages_packaged_mac_update() {
        let Ok(version) = std::env::var("OGB_TEST_VERSION") else {
            return;
        };
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        let zip = PathBuf::from(format!(
            "target/bundle/OscGoesBrrr-macos-{arch}-{version}.zip"
        ));
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join("Installed OGB.app");
        let staged = prepare(current, &zip).unwrap();
        drop(staged);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
