use anyhow::{Context, Result, ensure};
use semver::Version;
use serde_json::{Value, json};
use std::{fs, path::Path};

const ASSETS: &[(&str, &str, &str)] = &[
    ("windowsX64Setup", "windows-setup", "exe"),
    ("windowsX64Portable", "windows-portable", "exe"),
    ("macArm64Dmg", "macos-arm64", "dmg"),
    ("macArm64Zip", "macos-arm64", "zip"),
    ("macX64Dmg", "macos-x64", "dmg"),
    ("macX64Zip", "macos-x64", "zip"),
    ("linuxX64AppImage", "linux", "AppImage"),
];

fn https(value: &Value) -> Result<&str> {
    let text = value.as_str().context("Missing release URL")?;
    ensure!(url::Url::parse(text)?.scheme() == "https", "Expected HTTPS");
    Ok(text)
}

fn artifacts(release: &Value, version: &Version) -> Result<Value> {
    let assets = release["assets"].as_array().context("Missing assets")?;
    let mut files = json!({});
    for &(key, platform, extension) in ASSETS {
        let name = format!("OscGoesBrrr-{platform}-{version}.{extension}");
        let asset = assets
            .iter()
            .find(|item| item["name"] == name)
            .with_context(|| format!("Missing {name}"))?;
        let size = asset["size"]
            .as_u64()
            .filter(|&n| n > 0)
            .with_context(|| format!("Invalid size for {name}"))?;
        let url = https(&asset["browser_download_url"])?;
        files[key] = json!({"url": url, "size": size});
    }
    // Keep the original native keys for clients that still request them.
    files["nativeWindowsX64"] = files["windowsX64Portable"].clone();
    files["nativeMacArm64"] = files["macArm64Zip"].clone();
    files["nativeMacX64"] = files["macX64Zip"].clone();
    Ok(files)
}

fn read(path: &Path, fallback: Value) -> Result<Value> {
    if !path.try_exists()? {
        return Ok(fallback);
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn write(path: &Path, value: &Value) -> Result<()> {
    fs::write(path, format!("{}\n", serde_json::to_string_pretty(value)?))?;
    Ok(())
}

pub fn publish(channel: &str, dir: &Path, release: &Value) -> Result<()> {
    let tag = release["tag_name"].as_str().context("Missing tag")?;
    let version = Version::parse(tag.strip_prefix('v').context("Expected v-prefixed tag")?)?;
    super::check_channel(channel, &version)?;
    let stable = channel == "stable";
    ensure!(
        release["draft"] == false && release["prerelease"] == !stable,
        "Unexpected release status"
    );
    let date = release["published_at"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Unpublished release")?;
    let link = https(&release["html_url"])?;
    let path = dir.join("v2.json");
    let legacy_path = dir.join("updates.json");
    let mut current = read(&path, json!({"channels": {}}))?;
    ensure!(current["channels"].is_object(), "Invalid release feed");
    let legacy = if stable {
        read(&legacy_path, Value::Null)?
    } else {
        Value::Null
    };
    for previous in [
        &current["channels"][channel]["version"],
        &legacy["latestVersion"],
    ] {
        if !previous.is_null()
            && Version::parse(previous.as_str().context("Invalid previous version")?)? > version
        {
            println!("Skipping stale {channel} release {version}");
            return Ok(());
        }
    }
    let files = artifacts(release, &version)?;
    current["channels"][channel] = json!({
        "version": version.to_string(),
        "publishedAt": date,
        "release": link,
        "artifacts": files
    });
    write(&path, &current)?;
    if stable {
        let legacy = json!({
            "latestVersion": version.to_string(),
            "latestInstaller": files["windowsX64Setup"]["url"],
            "downloadUrls": {
                "generic": link,
                "windowsSetup": files["windowsX64Setup"]["url"],
                "windowsPortable": files["windowsX64Portable"]["url"],
                "linuxAppImage": files["linuxX64AppImage"]["url"]
            }
        });
        write(&legacy_path, &legacy)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Value {
        let assets: Vec<_> = ASSETS
            .iter()
            .map(|(_, platform, ext)| {
                let name = format!("OscGoesBrrr-{platform}-{version}.{ext}");
                json!({
                    "name": name,
                    "size": 123,
                    "browser_download_url": format!("https://example.com/{name}")
                })
            })
            .collect();
        json!({
            "draft": false,
            "prerelease": version.contains("-beta."),
            "published_at": "2026-01-01T00:00:00Z",
            "html_url": "https://example.com/release",
            "tag_name": format!("v{version}"),
            "assets": assets
        })
    }

    #[test]
    fn preserves_channels_and_prevents_rollbacks() {
        let dir = tempfile::tempdir().unwrap();
        let publish_version = |ch, v| publish(ch, dir.path(), &release(v)).unwrap();
        publish_version("stable", "2.2.0");
        publish_version("beta", "2.3.0-beta.0");
        publish_version("stable", "2.1.0");
        let feed = read(&dir.path().join("v2.json"), Value::Null).unwrap();
        let stable = &feed["channels"]["stable"];
        assert_eq!(stable["version"], "2.2.0");
        assert_eq!(feed["channels"]["beta"]["version"], "2.3.0-beta.0");
        let files = &stable["artifacts"];
        assert_eq!(files["nativeWindowsX64"], files["windowsX64Portable"]);
        assert_eq!(files["nativeMacArm64"], files["macArm64Zip"]);
        assert_eq!(files["nativeMacX64"], files["macX64Zip"]);
        assert_eq!(files["linuxX64AppImage"]["size"], 123);
        assert_eq!(
            files["linuxX64AppImage"]["url"],
            "https://example.com/OscGoesBrrr-linux-2.2.0.AppImage"
        );
        assert_eq!(
            feed["channels"]["beta"]["artifacts"]["linuxX64AppImage"]["url"],
            "https://example.com/OscGoesBrrr-linux-2.3.0-beta.0.AppImage"
        );
        let old = read(&dir.path().join("updates.json"), Value::Null).unwrap();
        assert_eq!(old["latestVersion"], "2.2.0");
        assert_eq!(old["latestInstaller"], files["windowsX64Setup"]["url"]);
        assert_eq!(
            old["downloadUrls"]["linuxAppImage"],
            files["linuxX64AppImage"]["url"]
        );
    }

    #[test]
    fn rejects_missing_or_invalid_artifacts() {
        let mut data = release("2.2.0");
        let version = Version::new(2, 2, 0);
        for asset in [json!(null), json!(0), json!(-1)] {
            data["assets"][0]["size"] = asset;
            assert!(artifacts(&data, &version).is_err());
        }
        data["assets"][0]["size"] = json!(123);
        data["assets"][0]["browser_download_url"] = json!("http://example.com");
        assert!(artifacts(&data, &version).is_err());
        data["assets"] = json!([]);
        assert!(artifacts(&data, &version).is_err());
    }
}
