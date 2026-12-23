use anyhow::{Result, ensure};
use semver::{Prerelease, Version};
use std::process::Command;

fn git(args: &[&str]) -> Result<String> {
    let output = Command::new("git").args(args).output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

pub fn next(channel: &str) -> Result<Version> {
    let tags = git(&["tag", "--merged", "HEAD", "--list", "v*"])?;
    let versions: Vec<_> = tags
        .lines()
        .filter_map(|tag| Version::parse(&tag[1..]).ok())
        .collect();
    let stable = versions.iter().filter(|v| v.pre.is_empty()).max();
    let beta = versions
        .iter()
        .filter(|v| super::check_channel("beta", v).is_ok())
        .max();
    let range = stable.map_or_else(|| "HEAD".to_owned(), |v| format!("v{v}..HEAD"));
    let commits = git(&["log", "--format=%s%x00%b%x00", &range])?;
    bump(stable, beta, &commits, channel)
}

fn bump(
    stable: Option<&Version>,
    beta: Option<&Version>,
    commits: &str,
    channel: &str,
) -> Result<Version> {
    let base = stable.cloned().unwrap_or_else(|| Version::new(0, 0, 0));
    let mut feature = false;
    let mut breaking = false;
    let mut parts = commits.split('\0');
    while let (Some(subject), Some(body)) = (parts.next(), parts.next()) {
        if let Some((kind, _)) = subject.trim().split_once(": ") {
            feature |= kind == "feat" || kind.starts_with("feat(");
            breaking |= kind.ends_with('!');
        }
        breaking |= body.lines().any(|line| {
            line.starts_with("BREAKING CHANGE:") || line.starts_with("BREAKING-CHANGE:")
        });
    }
    let mut next = if breaking {
        Version::new(base.major + 1, 0, 0)
    } else if feature {
        Version::new(base.major, base.minor + 1, 0)
    } else {
        Version::new(base.major, base.minor, base.patch + 1)
    };
    let mut number = 0;
    if let Some(beta) = beta {
        let target = Version::new(beta.major, beta.minor, beta.patch);
        if target >= next {
            next = target;
            number = beta.pre.as_str()["beta.".len()..].parse::<u64>()? + 1;
        }
    }
    if channel == "beta" {
        next.pre = Prerelease::new(&format!("beta.{number}"))?;
    }
    Ok(next)
}

#[test]
fn stable_and_beta_share_a_target_version() {
    let stable = Version::new(2, 1, 40);
    let beta = Version::parse("2.1.41-beta.2").unwrap();
    let next = |log, channel| {
        bump(Some(&stable), Some(&beta), log, channel)
            .unwrap()
            .to_string()
    };
    assert_eq!(next("ordinary commit\0\0", "stable"), "2.1.41");
    assert_eq!(next("fix: issue\0\0", "beta"), "2.1.41-beta.3");
    assert_eq!(next("feat(ui): new control\0\0", "beta"), "2.2.0-beta.0");
    assert_eq!(next("fix!: incompatible\0\0", "stable"), "3.0.0");
    assert_eq!(
        next("fix: change\0BREAKING CHANGE: schema\0", "stable"),
        "3.0.0"
    );
}
