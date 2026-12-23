//! Release automation runs separately so versioning doesn't require GUI dependencies.
mod manifest;
mod version;

use anyhow::{Result, bail, ensure};
use semver::Version;
use std::{env, io, path::Path};

fn check_channel(channel: &str, version: &Version) -> Result<()> {
    let valid = match channel {
        "stable" => version.pre.is_empty(),
        "beta" => version
            .pre
            .as_str()
            .strip_prefix("beta.")
            .is_some_and(|n| n.parse::<u64>().is_ok()),
        _ => false,
    };
    ensure!(
        valid && version.build.is_empty(),
        "Invalid {channel} version {version}"
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, channel] if cmd == "version" => {
            let version = version::next(channel)?;
            check_channel(channel, &version)?;
            println!("{version}");
        }
        [cmd, channel, dir] if cmd == "manifest" => {
            let release = serde_json::from_reader(io::stdin().lock())?;
            manifest::publish(channel, Path::new(dir), &release)?;
        }
        _ => {
            bail!("Usage: ogb-release version <stable|beta> or manifest <stable|beta> <directory>")
        }
    }
    Ok(())
}
