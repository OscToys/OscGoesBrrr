//! Only install compatible artifacts from the v2 release feed.
#[cfg(any(target_os = "macos", test))]
mod mac;

use crate::{
    config::{Object, ReleaseChannel, decode},
    runtime::Shared,
};
use anyhow::{Result, ensure};
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
#[cfg(not(target_os = "macos"))]
use std::process::Command;
use std::{collections::HashMap, num::NonZeroU64};
use std::{
    io::{Read, Write},
    path::PathBuf,
    thread,
    time::Duration,
};
#[cfg(any(windows, target_os = "macos", test))]
use tempfile::NamedTempFile;

pub const VERSION: &str = match option_env!("OGB_RELEASE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
#[derive(Clone, PartialEq)]
pub enum Status {
    Downloading(String),
    Ready(String),
    Manual(String, String),
    Failed,
}
pub struct Update {
    pub status: Status,
    pending: Option<Installation>,
}

// Dropping an unconfirmed update also drops its temporary file or staging directory.
pub type Installer = Box<dyn FnOnce() -> Result<()> + Send>;

pub enum Installation {
    // AppKit may exit without returning from the event loop. Its helper
    // waits for this process to die before replacing the bundle.
    #[cfg(any(target_os = "macos", test))]
    BeforeQuit(Installer),
    #[cfg(any(not(target_os = "macos"), test))]
    AfterExit(Installer),
}

enum Destination {
    #[cfg(windows)]
    Setup,
    #[cfg(target_os = "linux")]
    AppImage(PathBuf),
    #[cfg(target_os = "macos")]
    Mac(PathBuf),
}

#[cfg(windows)]
fn windows_update(portable: bool) -> (&'static str, Option<Destination>) {
    if portable {
        ("windowsX64Portable", None)
    } else {
        ("windowsX64Setup", Some(Destination::Setup))
    }
}

impl Update {
    pub fn ready(version: String, install: Installation) -> Self {
        Self {
            status: Status::Ready(version),
            pending: Some(install),
        }
    }

    fn failed() -> Self {
        Self {
            status: Status::Failed,
            pending: None,
        }
    }
}

// Claim the displayed offer only after both documents have been saved.
// Switching channels while the save is pending can invalidate it.
pub fn prepare_install(shared: &Shared, expected: &Status) -> Result<bool> {
    let mut state = shared.lock().unwrap();
    let Some(update) = state.update.as_mut().filter(|u| &u.status == expected) else {
        return Ok(false);
    };
    match update.pending.take() {
        None => return Ok(false),
        #[cfg(any(not(target_os = "macos"), test))]
        Some(Installation::AfterExit(install)) => state.install_after_exit = Some(install),
        #[cfg(any(target_os = "macos", test))]
        Some(Installation::BeforeQuit(install)) => {
            drop(state);
            if let Err(error) = install() {
                shared.lock().unwrap().update = Some(Update::failed());
                return Err(error);
            }
        }
    }
    Ok(true)
}

#[cfg(windows)]
fn launch_setup(file: NamedTempFile) -> Result<()> {
    use std::os::windows::process::CommandExt;

    // Close the writable handle before Windows maps the downloaded executable.
    let mut path = file.into_temp_path();
    let setup = Command::new(&path)
        .arg("--updated")
        .current_dir(path.parent().unwrap())
        .spawn()?;

    // Setup needs this process to exit before it can replace the installed app.
    // Let a hidden helper remove just the staged file once setup has exited.
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let powershell =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let cleanup = Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg("Wait-Process -Id $env:OGB_SETUP_PID -ErrorAction SilentlyContinue; Remove-Item -LiteralPath $env:OGB_SETUP_PATH -Force")
        .env("OGB_SETUP_PID", setup.id().to_string())
        .env("OGB_SETUP_PATH", &path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if cleanup.is_ok() {
        path.disable_cleanup(true);
    }
    Ok(())
}

#[derive(Deserialize)]
struct Manifest {
    // Decode channels and platform files independently. New platforms and
    // experimental channels must not prevent a stable client from updating.
    channels: HashMap<String, Value>,
}

#[derive(Deserialize)]
struct Release {
    version: String,
    #[serde(default)]
    release: Option<String>,
    #[serde(default)]
    artifacts: HashMap<String, Value>,
}

#[derive(Deserialize)]
struct Artifact {
    url: String,
    size: NonZeroU64,
}

enum Target {
    Download(Artifact, Option<String>),
    Manual(String),
}

fn https(value: &str) -> bool {
    value.starts_with("https://") && url::Url::parse(value).is_ok_and(|url| url.has_host())
}

impl Manifest {
    fn select(
        &self,
        version: &Version,
        key: &str,
        channel: ReleaseChannel,
        rosetta: bool,
    ) -> Option<(Version, Target)> {
        let name = match channel {
            ReleaseChannel::Stable => "stable",
            ReleaseChannel::Beta => "beta",
        };
        let release: Release = decode(self.channels.get(name)?).ok()?;
        let next = Version::parse(&release.version).ok()?;
        if next == *version && !(rosetta && key == "macArm64Zip") {
            return None;
        }
        let page = release.release.filter(|url| https(url));
        if let Some(file) = release.artifacts.get(key)
            && let Ok(artifact) = decode::<Artifact>(file)
            && https(&artifact.url)
        {
            return Some((next, Target::Download(artifact, page)));
        }
        if next == *version {
            return None;
        }
        Some((next, Target::Manual(page?)))
    }
}

// A revision distinguishes an old check even after switching away and back.
#[derive(Default)]
pub struct Watch {
    channel: Option<ReleaseChannel>,
    revision: u64,
    pending: Option<ReleaseChannel>,
    workers: Vec<thread::Thread>,
    active: Option<ureq::Agent>,
}

impl Watch {
    pub fn cancel(&mut self) {
        if let Some(agent) = self.active.take() {
            agent.shutdown();
        }
    }

    pub fn set_channel(&mut self, channel: Option<ReleaseChannel>) -> bool {
        if self.channel == channel {
            return false;
        }
        self.channel = channel;
        self.pending = channel;
        self.revision += 1;
        self.cancel();
        for worker in &self.workers {
            worker.unpark();
        }
        true
    }
}

struct Check<'a> {
    state: &'a Shared,
    revision: u64,
}

impl Check<'_> {
    fn register(&self, agent: &ureq::Agent) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.quit || state.update_watch.revision != self.revision {
            return false;
        }
        state.update_watch.active = Some(agent.clone());
        true
    }

    fn current(&self) -> bool {
        let state = self.state.lock().unwrap();
        !state.quit && state.update_watch.revision == self.revision
    }

    fn publish(&self, update: Update) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.quit || state.update_watch.revision != self.revision {
            return false;
        }
        state.update = Some(update);
        true
    }
}

fn download(
    request: &Check,
    agent: &ureq::Agent,
    uri: &str,
    size: u64,
    target: Destination,
) -> Result<Installation> {
    ensure!(
        (1..=512 * 1024 * 1024).contains(&size),
        "Invalid update size"
    );
    let mut body = agent
        .get(uri)
        .call()?
        .into_body()
        .into_reader()
        .take(size + 1);
    ensure!(request.current(), "Update cancelled");
    #[cfg(target_os = "linux")]
    let Destination::AppImage(image) = target;
    #[cfg(target_os = "linux")]
    let mut file = crate::appimage::stage(&image)?;
    #[cfg(windows)]
    let mut file = tempfile::Builder::new()
        .prefix("OGB-update-")
        .suffix(".exe")
        .tempfile()?;
    #[cfg(target_os = "macos")]
    let mut file = NamedTempFile::new()?;
    let mut buffer = [0; 64 * 1024];
    let mut received = 0;
    loop {
        ensure!(request.current(), "Update cancelled");
        let n = body.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        ensure!(request.current(), "Update cancelled");
        received += n as u64;
        file.write_all(&buffer[..n])?;
    }
    ensure!(received == size, "Incomplete update");
    ensure!(request.current(), "Update cancelled");
    file.flush()?;
    #[cfg(target_os = "linux")]
    {
        crate::appimage::validate(file.as_file())?;
        Ok(Installation::AfterExit(Box::new(move || {
            crate::appimage::replace(&image, file)?;
            Command::new(image)
                .args(std::env::args_os().skip(1))
                .spawn()?;
            Ok(())
        })))
    }
    #[cfg(windows)]
    {
        let Destination::Setup = target;
        Ok(Installation::AfterExit(Box::new(move || {
            launch_setup(file)
        })))
    }
    #[cfg(target_os = "macos")]
    {
        let Destination::Mac(current) = target;
        let staged = mac::prepare(current, file.path())?;
        Ok(Installation::BeforeQuit(Box::new(move || staged.install())))
    }
}

fn check(request: &Check, channel: ReleaseChannel) -> Result<()> {
    let version = Version::parse(VERSION)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        // Agent shutdown interrupts existing sockets. DNS and TCP setup
        // happen before there is a socket available to interrupt.
        .timeout_resolve(Some(Duration::from_secs(4)))
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_per_read(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    if !request.register(&agent) {
        return Ok(());
    }
    let bytes = agent
        .get(format!(
            "https://updates.osc.toys/v2.json?version={version}"
        ))
        .call()?
        .into_body()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()?;
    let Object(manifest): Object<Manifest> = serde_json::from_slice(&bytes)?;
    #[cfg(target_os = "macos")]
    let rosetta = mac::translated();
    #[cfg(not(target_os = "macos"))]
    let rosetta = false;
    let (key, destination) = match (std::env::consts::OS, std::env::consts::ARCH) {
        #[cfg(windows)]
        ("windows", "x86_64") => {
            let exe = std::env::current_exe()?;
            windows_update(crate::storage::portable_executable(&exe).is_some())
        }
        #[cfg(target_os = "macos")]
        ("macos", arch) => {
            let Some(key) = mac::key(arch, rosetta) else {
                return Ok(());
            };
            let exe = std::env::current_exe()?;
            (key, mac::bundle(&exe).map(Destination::Mac))
        }
        #[cfg(target_os = "linux")]
        ("linux", "x86_64") => (
            "linuxX64AppImage",
            crate::appimage::current().map(Destination::AppImage),
        ),
        _ => return Ok(()),
    };
    let Some((next, target)) = manifest.select(&version, key, channel, rosetta) else {
        return Ok(());
    };
    let (artifact, page) = match target {
        Target::Download(file, page) => (file, page),
        Target::Manual(page) => {
            request.publish(Update {
                status: Status::Manual(next.to_string(), page),
                pending: None,
            });
            return Ok(());
        }
    };
    let uri = &artifact.url;
    let size = artifact.size.get();
    let update = if let Some(target) = destination {
        if !request.publish(Update {
            status: Status::Downloading(next.to_string()),
            pending: None,
        }) {
            return Ok(());
        }
        let result = download(request, &agent, uri, size, target);
        if !request.current() {
            return Ok(());
        }
        finish_download(request, next, page, result)
    } else {
        // A deliberately manual update (including Windows portable) should
        // offer the actual file. Only failed automatic downloads need a fallback.
        Update {
            status: Status::Manual(next.to_string(), artifact.url),
            pending: None,
        }
    };
    request.publish(update);
    Ok(())
}

fn finish_download(
    request: &Check,
    version: Version,
    page: Option<String>,
    result: Result<Installation>,
) -> Update {
    match result {
        Ok(pending) => Update::ready(version.to_string(), pending),
        Err(e) => {
            request
                .state
                .lock()
                .unwrap()
                .log(format!("Update download: {e}"));
            Update {
                status: page.map_or(Status::Failed, |url| {
                    Status::Manual(version.to_string(), url)
                }),
                pending: None,
            }
        }
    }
}

// Socket shutdown on Windows can leave a synchronous read pending. A second
// worker can service any number of switches while that read unwinds. The
// single pending slot coalesces rapid changes instead of queuing old checks.
pub fn workers() -> [fn(Shared); 2] {
    [|state| watch(state, check); 2]
}

fn watch(state: Shared, check: impl Fn(&Check, ReleaseChannel) -> Result<()>) {
    state
        .lock()
        .unwrap()
        .update_watch
        .workers
        .push(thread::current());
    loop {
        let (revision, channel) = {
            let mut s = state.lock().unwrap();
            if s.quit {
                return;
            }
            (s.update_watch.revision, s.update_watch.pending.take())
        };
        let Some(selected) = channel else {
            thread::park();
            continue;
        };
        let request = Check {
            state: &state,
            revision,
        };
        if let Err(e) = check(&request, selected)
            && request.publish(Update::failed())
        {
            state.lock().unwrap().log(format!("Update check: {e}"));
        }
        let mut s = state.lock().unwrap();
        if s.update_watch.revision == revision {
            s.update_watch.active = None;
        }
    }
}

#[test]
fn switching_channels_bypasses_stalled_headers_and_body() {
    use std::{net::TcpListener, sync::mpsc};
    for body in [false, true] {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let state = Shared::default();
        state
            .lock()
            .unwrap()
            .update_watch
            .set_channel(Some(ReleaseChannel::Stable));
        let (tx, rx) = mpsc::channel();
        let clients = [(); 2].map(|_| {
            let shared = state.clone();
            let url = url.clone();
            let tx = tx.clone();
            thread::spawn(move || {
                watch(shared, |request, selected| {
                    if request.revision == 1 {
                        let agent: ureq::Agent = ureq::Agent::config_builder()
                            .proxy(None)
                            .timeout_global(Some(Duration::from_secs(10)))
                            .build()
                            .into();
                        assert!(request.register(&agent));
                        let _ = agent.get(&url).call()?.body_mut().read_to_vec()?;
                    }
                    if request.current() {
                        tx.send(selected).unwrap();
                    }
                    Ok(())
                })
            })
        });
        server.set_nonblocking(true).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut peer = loop {
            if let Ok((socket, _)) = server.accept() {
                break socket;
            }
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        };
        peer.set_nonblocking(false).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut buf = [0; 1024];
        assert!(peer.read(&mut buf).unwrap() > 0);
        if body {
            peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nx")
                .unwrap();
        }
        assert!(rx.recv_timeout(Duration::from_millis(60)).is_err());
        for channel in [ReleaseChannel::Beta, ReleaseChannel::Stable] {
            state
                .lock()
                .unwrap()
                .update_watch
                .set_channel(Some(channel));
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), channel);
        }
        state.lock().unwrap().quit = true;
        drop(peer);
        for client in clients {
            client.thread().unpark();
            client.join().unwrap();
        }
        assert!(state.lock().unwrap().update.is_none());
    }
}

#[test]
fn failed_automatic_download_offers_only_the_selected_https_release_page() {
    let state = Shared::default();
    let request = Check {
        state: &state,
        revision: 0,
    };
    for page in [
        "https://example.com/release",
        "http://example.com/release",
        "",
    ] {
        let manifest: Manifest = decode(&serde_json::json!({"channels": {"beta": {
            "version": "1.1.0-beta.2",
            "release": page,
            "artifacts": {"file": {"url":"https://example.com/broken", "size":10}}
        }}}))
        .unwrap();
        let Some((version, Target::Download(_, fallback))) =
            manifest.select(&Version::new(2, 0, 0), "file", ReleaseChannel::Beta, false)
        else {
            panic!("expected a download");
        };
        let failed = finish_download(&request, version, fallback, Err(anyhow::anyhow!("offline")));
        assert!(failed.pending.is_none());
        if page.starts_with("https://") {
            assert!(matches!(failed.status, Status::Manual(_, url) if url == page));
        } else {
            assert!(matches!(failed.status, Status::Failed));
        }
    }
}

#[test]
#[cfg(windows)]
fn installed_windows_builds_use_setup_for_upgrades_and_downgrades() {
    use serde_json::json;

    let (key, destination) = windows_update(false);
    assert!(matches!(destination, Some(Destination::Setup)));
    assert_eq!(key, "windowsX64Setup");
    let manifest: Manifest = decode(&json!({"channels": {
        "stable": {
            "version": "2.0.0",
            "artifacts": {
                "windowsX64Setup": {"url": "https://example.com/electron-setup.exe", "size": 40}
            }
        },
        "beta": {
            "version": "3.0.0-beta.1",
            "artifacts": {
                "windowsX64Setup": {"url": "https://example.com/rust-setup.exe", "size": 42},
                "windowsX64Portable": {"url": "https://example.com/portable.exe", "size": 43}
            }
        }
    }}))
    .unwrap();
    let current = Version::parse("2.5.0").unwrap();
    for (channel, expected) in [
        (
            ReleaseChannel::Stable,
            "https://example.com/electron-setup.exe",
        ),
        (ReleaseChannel::Beta, "https://example.com/rust-setup.exe"),
    ] {
        assert!(matches!(
            manifest.select(&current, key, channel, false),
            Some((_, Target::Download(file, _))) if file.url == expected
        ));
    }
    let (key, destination) = windows_update(true);
    assert!(destination.is_none());
    assert_eq!(key, "windowsX64Portable");
    assert!(matches!(
        manifest.select(&current, key, ReleaseChannel::Beta, false),
        Some((_, Target::Download(file, _))) if file.url == "https://example.com/portable.exe"
    ));
}

#[cfg(windows)]
#[test]
fn failed_setup_launch_discards_download() {
    let file = tempfile::Builder::new().suffix(".exe").tempfile().unwrap();
    let path = file.path().to_owned();
    assert!(launch_setup(file).is_err());
    assert!(!path.exists());
}

#[test]
fn rosetta_offers_same_version_only_with_a_native_archive() {
    use serde_json::json;

    let manifest: Manifest = decode(&json!({"channels": {
        "stable": {
            "version": "2.0.0",
            "release": "https://example.com/release",
            "artifacts": {
                "macArm64Zip": {"url":"https://example.com/arm.zip","size":100},
                "macX64Zip": {"url":"https://example.com/intel.zip","size":100}
            }
        }
    }}))
    .unwrap();
    let version = Version::parse("2.0.0").unwrap();
    let select =
        |key, translated| manifest.select(&version, key, ReleaseChannel::Stable, translated);
    assert!(select("macArm64Zip", false).is_none());
    assert!(select("macX64Zip", true).is_none());
    assert!(matches!(
        select("macArm64Zip", true),
        Some((_, Target::Download(file, _))) if file.url == "https://example.com/arm.zip"
    ));
    let mut missing = manifest;
    missing.channels.get_mut("stable").unwrap()["artifacts"] = json!({});
    assert!(
        missing
            .select(&version, "macArm64Zip", ReleaseChannel::Stable, true)
            .is_none()
    );
}

#[test]
fn follows_only_the_selected_version_in_both_directions() {
    use ReleaseChannel::{Beta, Stable};
    use serde_json::json;

    let stable = Version::parse("3.0.0").unwrap();
    let beta = Version::parse("2.6.0-beta.1").unwrap();
    let page = "https://example.com/releases/3";
    let manifest: Manifest = decode(&json!({"channels": {
        "stable": {
            "version": stable.to_string(),
            "release": page,
            "artifacts": {"windowsX64Setup": {"url": "https://example.com/setup.exe", "size": 40}}
        },
        "beta": {
            "version": beta.to_string(),
            "artifacts": {"windowsX64Portable": {"url": "https://example.com/beta.exe", "size": 42}}
        }
    }}))
    .unwrap();
    let key = "windowsX64Portable";
    assert!(manifest.select(&stable, key, Stable, false).is_none());
    assert!(manifest.select(&beta, key, Beta, false).is_none());
    assert!(matches!(
        manifest.select(&stable, key, Beta, false),
        Some((v, Target::Download(..))) if v == beta
    ));
    for installed in [beta, Version::parse("3.1.0-beta.1").unwrap()] {
        assert!(matches!(
            manifest.select(&installed, key, Stable, false),
            Some((v, Target::Manual(link))) if v == stable && link == page
        ));
    }
    let stable_only: Manifest = decode(&json!({"channels": {
        "stable": {"version": "2.0.0", "release": page}
    }}))
    .unwrap();
    assert!(stable_only.select(&stable, key, Beta, false).is_none());
}

#[test]
fn switching_channels_discards_staged_files_and_ignores_stale_results() {
    use crate::runtime::Settings;
    use serde_json::json;

    let state = Shared::default();
    let stable = std::sync::Arc::new(Settings::default());
    let mut config = crate::config::defaults();
    config["releaseChannel"] = json!("beta");
    let beta = std::sync::Arc::new(Settings::new(&config));
    state.lock().unwrap().set_config(Some(stable.clone()));
    let check = Check {
        state: &state,
        revision: state.lock().unwrap().update_watch.revision,
    };
    let file = NamedTempFile::new().unwrap();
    let path = file.path().to_owned();
    assert!(check.publish(Update {
        status: Status::Ready("2.0.0".into()),
        pending: Some(Installation::AfterExit(Box::new(move || {
            drop(file);
            Ok(())
        }))),
    }));
    state.lock().unwrap().set_config(Some(stable.clone()));
    assert!(check.current());
    assert!(path.exists());
    state.lock().unwrap().set_config(Some(beta));
    assert!(!path.exists());
    state.lock().unwrap().set_config(Some(stable));
    assert!(!check.publish(Update {
        status: Status::Failed,
        pending: None,
    }));
    assert!(state.lock().unwrap().update.is_none());
}

#[test]
fn skip_incompatible_artifacts_and_respect_channels() {
    use serde_json::json;
    let mut data = json!({"channels":{
        "stable":{"version":"2.5.0","artifacts":{"windowsX64Setup":{"url":"https://example.com/old.exe"}}},
        "beta":{"version":"2.6.0-beta.1","artifacts":{"windowsX64Portable":{"url":"https://example.com/new.exe","size":42}}}
    }});
    let v = Version::parse("2.4.0").unwrap();
    let key = "windowsX64Portable";
    let parse = |data: &Value| decode::<Manifest>(data).unwrap();
    assert!(
        parse(&data)
            .select(&v, key, ReleaseChannel::Stable, false)
            .is_none()
    );
    let beta = Version::parse("2.4.0-beta.1").unwrap();
    assert_eq!(
        parse(&data)
            .select(&beta, key, ReleaseChannel::Beta, false)
            .unwrap()
            .0
            .to_string(),
        "2.6.0-beta.1"
    );
    for bad in [
        json!({"url":"http://example.com/native.exe","size":10}),
        json!({"url":"https://","size":10}),
        json!({"url":"https://example.com/native.exe","size":0}),
        json!({"url":"https://example.com/native.exe","size":"10"}),
        json!({"url":"https://example.com/native.exe"}),
    ] {
        data["channels"]["stable"]["artifacts"][key] = bad;
        assert!(
            parse(&data)
                .select(&v, key, ReleaseChannel::Stable, false)
                .is_none()
        );
        assert!(
            parse(&data)
                .select(&beta, key, ReleaseChannel::Beta, false)
                .is_some()
        );
    }
    data["channels"]["beta"] = json!(false);
    data["channels"]["stable"]["artifacts"][key] =
        json!({"url":"https://example.com/native.exe","size":10});
    let (_, Target::Download(file, _)) = parse(&data)
        .select(&v, key, ReleaseChannel::Stable, false)
        .unwrap()
    else {
        panic!("expected a native download");
    };
    assert_eq!(file.size.get(), 10);
}
