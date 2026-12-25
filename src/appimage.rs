//! The executable inside the AppImage lives on a temporary, read-only mount.
//! Updates and portable data belong beside the image the user launched.
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    os::unix::fs::{FileExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub fn current() -> Option<PathBuf> {
    let image = PathBuf::from(env::var_os("APPIMAGE")?);
    let mount = PathBuf::from(env::var_os("APPDIR")?);
    let exe = env::current_exe().ok()?;
    launched_from(&image, &mount, &exe).then_some(image)
}

// A standalone process can inherit these variables from another AppImage.
fn launched_from(image: &Path, mount: &Path, exe: &Path) -> bool {
    image.is_absolute()
        && mount.is_absolute()
        && mount
            .canonicalize()
            .is_ok_and(|dir| exe == dir.join("usr/bin/ogb-native"))
}

pub fn stage(image: &Path) -> Result<NamedTempFile> {
    validate(&fs::File::open(image)?)?;
    let dir = image.parent().context("Missing AppImage directory")?;
    // Keep the final rename on the same filesystem, even if /tmp is elsewhere.
    Ok(tempfile::Builder::new()
        .prefix(".ogb-update-")
        .tempfile_in(dir)?)
}

pub fn validate(file: &fs::File) -> Result<()> {
    let mut header = [0; 11];
    file.read_exact_at(&mut header, 0)?;
    ensure!(
        header.starts_with(b"\x7fELF") && &header[8..] == b"AI\x02",
        "Expected a type 2 AppImage"
    );
    Ok(())
}

pub fn replace(image: &Path, file: NamedTempFile) -> Result<()> {
    let mode = fs::metadata(image)?.permissions().mode() & 0o777;
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    file.as_file().sync_all()?;
    drop(file.persist(image)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const HEADER: &[u8] = b"\x7fELF\x02\x01\x01\x00AI\x02";

    #[test]
    fn ignores_another_appimages_environment() {
        let dir = tempfile::tempdir().unwrap();
        let mount = dir.path().canonicalize().unwrap();
        let image = dir.path().join("My OGB.AppImage");
        let exe = mount.join("usr/bin/ogb-native");
        assert!(launched_from(&image, &mount, &exe));
        assert!(!launched_from(
            &image,
            &mount,
            Path::new("/usr/bin/ogb-native")
        ));
        assert!(!launched_from(Path::new("relative.AppImage"), &mount, &exe));
    }

    #[test]
    fn stages_beside_the_image_and_preserves_its_mode_on_install() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let image = dir.path().join("My OGB.AppImage");
        fs::write(&image, HEADER)?;
        fs::set_permissions(&image, fs::Permissions::from_mode(0o750))?;
        let mut pending = stage(&image)?;
        assert_eq!(pending.path().parent(), Some(dir.path()));
        pending.write_all(HEADER)?;
        pending.write_all(b"new")?;
        validate(pending.as_file())?;
        assert_eq!(fs::read(&image)?, HEADER);
        replace(&image, pending)?;
        assert_eq!(fs::read(&image)?, [HEADER, b"new"].concat());
        assert_eq!(fs::metadata(&image)?.permissions().mode() & 0o777, 0o750);
        Ok(())
    }

    #[test]
    fn stages_packaged_appimage() -> Result<()> {
        let Ok(version) = env::var("OGB_TEST_VERSION") else {
            return Ok(());
        };
        let package = format!("target/bundle/OscGoesBrrr-linux-{version}.AppImage");
        let dir = tempfile::tempdir()?;
        let image = dir.path().join("Renamed app.AppImage");
        fs::write(&image, HEADER)?;
        fs::set_permissions(&image, fs::Permissions::from_mode(0o750))?;
        let mut pending = stage(&image)?;
        std::io::copy(&mut fs::File::open(package)?, &mut pending)?;
        validate(pending.as_file())?;
        replace(&image, pending)?;
        assert!(
            std::process::Command::new(&image)
                .arg("--appimage-version")
                .status()?
                .success()
        );
        Ok(())
    }

    #[test]
    fn invalid_downloads_leave_the_installed_image_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let image = dir.path().join("OGB.AppImage");
        fs::write(&image, HEADER)?;
        for bytes in [b"short".as_slice(), b"\x7fELF not an AppImage"] {
            let mut pending = stage(&image)?;
            pending.write_all(bytes)?;
            assert!(validate(pending.as_file()).is_err());
        }
        assert_eq!(fs::read(&image)?, HEADER);
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}
