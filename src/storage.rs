pub(crate) mod history;

use crate::{config, runtime::Settings};
use anyhow::{Context, Result, ensure};
use serde_json::Value as V;
use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

pub fn directory() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    #[cfg(target_os = "linux")]
    let exe = crate::appimage::current().unwrap_or(exe);
    if let Some(p) = portable_executable(&exe) {
        return Ok(p
            .parent()
            .context("Missing executable directory")?
            .join("ogb-portable-data"));
    }
    installed_directory()
}

pub fn installed_directory() -> Result<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        dirs::data_dir()
    } else {
        dirs::config_dir()
    };
    Ok(base
        .context("No application data directory")?
        .join("OscGoesBrrr"))
}

pub fn portable_executable(exe: &Path) -> Option<PathBuf> {
    if let Some(path) = env::var_os("PORTABLE_EXECUTABLE_FILE").filter(|p| !p.is_empty()) {
        return Some(path.into());
    }
    if env::args_os().any(|v| v == "--portable") {
        return Some(exe.to_owned());
    }
    #[cfg(windows)]
    if !cfg!(debug_assertions) {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};

        // Both NSIS installers use this per-user key. The portable artifact
        // is the same binary and can have any name after a manual update.
        let installed = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\6b407429-ea50-501f-afdf-dc32083a30d1")
            .and_then(|key| key.get_value::<String, _>("InstallLocation"))
            .ok()
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|dir| dir.join(r"Programs\OscGoesBrrr")));
        return windows_portable(exe, installed.as_deref());
    }
    // Preserve the existing opt-in convention for dev builds and other OSes.
    exe.file_stem()
        .is_some_and(|s| {
            s.to_string_lossy()
                .to_ascii_lowercase()
                .contains("-portable")
        })
        .then(|| exe.to_owned())
}

#[cfg(windows)]
fn windows_portable(exe: &Path, installed: Option<&Path>) -> Option<PathBuf> {
    let same_directory = exe.parent().zip(installed).is_some_and(|(dir, install)| {
        let normalized = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
        normalized(dir)
            .as_os_str()
            .eq_ignore_ascii_case(normalized(install).as_os_str())
    });
    (!same_directory).then(|| exe.to_owned())
}

#[cfg(windows)]
#[test]
fn windows_portable_follows_install_location_even_after_rename() {
    let root = tempfile::tempdir().unwrap();
    let install = root.path().join("My custom location");
    fs::create_dir(&install).unwrap();
    let exe = install.join("renamed-portable.exe");
    let other = root.path().join("OGB.exe");
    assert_eq!(windows_portable(&exe, Some(&install)), None);
    assert_eq!(
        windows_portable(&exe, Some(&root.path().join("MY CUSTOM LOCATION"))),
        None
    );
    for location in [None, Some(install.as_path())] {
        assert_eq!(windows_portable(&other, location).as_ref(), Some(&other));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    Config,
    History,
}

impl DocumentKind {
    pub fn filename(self) -> &'static str {
        match self {
            Self::Config => "config.json",
            Self::History => "backendData.json",
        }
    }

    fn initial(self) -> V {
        match self {
            Self::Config => config::defaults(),
            Self::History => history::defaults(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operation {
    Check,
    Save,
    SaveAndOpen,
    Reload,
    Reset,
}

#[derive(Clone, Copy, Default)]
enum Retry {
    #[default]
    Ready,
    After(Instant, Duration),
    Conflict,
}

// A backup may already be durable when replacement fails. Retrying the
// commit must neither rotate it again nor expose the pending routes.
#[derive(Clone, Copy, Default, PartialEq)]
enum Migration {
    #[default]
    None,
    NeedsBackup,
    NeedsCommit,
}

// A missing file is a known state. A failed read cannot authorize a reset.
#[derive(Clone, PartialEq)]
struct DiskSnapshot {
    bytes: Option<Arc<[u8]>>,
}

#[derive(Clone)]
pub struct Revision {
    data: Arc<V>,
    disk: Option<DiskSnapshot>,
}

#[derive(Clone)]
pub struct Document {
    pub path: PathBuf,
    // Rendering borrows a snapshot. Only a validated change replaces it.
    pub data: Arc<V>,
    settings: Option<Arc<Settings>>,
    pub error: Option<String>,
    pub invalid: bool,
    pub generation: u64,
    original: Option<Arc<[u8]>>,
    // Invalid files can be explicitly reset, but must never become the
    // baseline for saving ordinary edits.
    observed: Option<DiskSnapshot>,
    dirty: Option<(Instant, Instant)>,
    retry: Retry,
    kind: DocumentKind,
    migration: Migration,
    resetting: bool,
}

// Keep the operation and its starting version with the snapshot all the way
// through completion. A reset must never be merged like an ordinary save.
pub struct DocumentJob {
    operation: Operation,
    started: Arc<V>,
    snapshot: Document,
}

impl DocumentJob {
    pub fn perform(&mut self) {
        self.snapshot.perform(self.operation);
    }

    pub fn path(&self) -> &Path {
        &self.snapshot.path
    }
}

fn read(path: &Path) -> Result<DiskSnapshot> {
    let bytes = match fs::read(path) {
        Ok(b) => Some(b.into()),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    Ok(DiskSnapshot { bytes })
}

impl Document {
    pub fn open(dir: &Path, kind: DocumentKind) -> Self {
        let mut doc = Self::new(dir.join(kind.filename()), kind);
        doc.reload();
        doc
    }

    fn new(path: PathBuf, kind: DocumentKind) -> Self {
        Self {
            path,
            data: kind.initial().into(),
            settings: None,
            original: None,
            observed: None,
            dirty: None,
            retry: Retry::Ready,
            migration: Migration::None,
            resetting: false,
            invalid: false,
            error: None,
            generation: 0,
            kind,
        }
    }

    pub fn reload(&mut self) {
        self.reload_from(read(&self.path));
    }

    fn reload_from(&mut self, source: Result<DiskSnapshot>) {
        self.observed = source.as_ref().ok().cloned();
        if let Err(e) = source.and_then(|snapshot| self.load(snapshot.bytes)) {
            self.invalid = true;
            self.error = Some(format!("{e:#}"));
        }
    }

    pub fn revision(&self) -> Revision {
        Revision {
            data: self.data.clone(),
            disk: self.observed.clone(),
        }
    }

    pub fn matches_revision(&self, revision: &Revision) -> bool {
        Arc::ptr_eq(&self.data, &revision.data) && self.observed == revision.disk
    }

    fn load(&mut self, original: Option<Arc<[u8]>>) -> Result<()> {
        let raw = match &original {
            // A file disappearing during an external edit is not a reset.
            None if self.generation == 0 && !self.invalid => self.kind.initial(),
            None => anyhow::bail!("File missing. Restore the file or reset it to defaults."),
            Some(b) => serde_json::from_slice(b)?,
        };
        let next = match self.kind {
            DocumentKind::History => raw.clone(),
            DocumentKind::Config => config::upgrade_config(raw.clone())?,
        };
        let migrated = raw["version"] != next["version"] || raw["plugins"] != next["plugins"];
        // Keep the accepted snapshot, unsaved edits and conflict baseline
        // together until the replacement has passed all validation.
        self.accept(next, true)?;
        self.dirty = None;
        self.retry = Retry::Ready;
        if original.is_none() || *self.data != raw {
            self.mark();
        }
        self.original = original;
        self.migration = if migrated {
            Migration::NeedsBackup
        } else {
            Migration::None
        };
        self.invalid = false;
        self.error = None;
        self.generation += 1;
        Ok(())
    }

    pub fn ready(&self) -> bool {
        !self.invalid && !self.migrating()
    }

    pub fn migrating(&self) -> bool {
        self.migration != Migration::None
    }

    pub fn active_settings(&self) -> Option<Arc<Settings>> {
        self.settings.as_ref().filter(|_| self.ready()).cloned()
    }

    #[cfg(test)]
    fn settings(&self) -> Arc<Settings> {
        self.settings.clone().unwrap()
    }

    fn accept(&mut self, next: V, loading: bool) -> Result<bool> {
        match self.kind {
            DocumentKind::History => {
                history::validate(&next)?;
                self.data = Arc::new(next);
            }
            DocumentKind::Config => {
                let settings = Settings::parse(next, loading, self.settings.as_deref())?;
                // A normalization such as removing an empty linear section can
                // turn a UI edit into a no-op. Keep both existing snapshots.
                if !loading && settings.document == self.data {
                    return Ok(false);
                }
                self.data = settings.document.clone();
                self.settings = Some(Arc::new(settings));
            }
        }
        Ok(true)
    }

    pub fn edit(&mut self, next: V) -> Result<bool> {
        ensure!(!self.resetting, "Reset in progress");
        ensure!(self.ready(), "Configuration is unavailable for editing");
        if *self.data == next || !self.accept(next, false)? {
            return Ok(false);
        }
        self.mark();
        Ok(true)
    }
    fn mark(&mut self) {
        let now = Instant::now();
        self.dirty.get_or_insert((now, now)).1 = now;
        if matches!(self.retry, Retry::After(..)) {
            self.retry = Retry::Ready;
        }
    }

    pub fn due(&self, now: Instant, check_disk: bool) -> Option<Operation> {
        let Some((first, last)) = self.dirty else {
            return check_disk.then_some(Operation::Check);
        };
        let ready = match self.retry {
            Retry::Conflict => false,
            Retry::After(at, _) => now >= at,
            Retry::Ready => {
                self.migrating()
                    || now.duration_since(last) >= Duration::from_millis(250)
                    || now.duration_since(first) >= Duration::from_secs(2)
            }
        };
        (ready && !self.invalid).then_some(Operation::Save)
    }

    pub fn conflicted(&self) -> bool {
        matches!(self.retry, Retry::Conflict)
    }

    pub fn resetting(&self) -> bool {
        self.resetting
    }

    // Ordinary saves permit edits against the current generation. A reset
    // replaces that generation, so freeze edits until the result is known.
    pub fn begin(&mut self, operation: Operation) -> DocumentJob {
        debug_assert!(!self.resetting);
        let job = DocumentJob {
            operation,
            started: self.data.clone(),
            snapshot: self.clone(),
        };
        self.resetting = operation == Operation::Reset;
        job
    }

    fn perform(&mut self, operation: Operation) {
        match operation {
            Operation::Check if self.dirty.is_none() => {
                let current = read(&self.path);
                let changed = match &current {
                    Ok(snapshot) => snapshot.bytes != self.original,
                    Err(_) => true,
                };
                if self.invalid || changed {
                    self.reload_from(current);
                }
            }
            Operation::Check => {}
            Operation::Save | Operation::SaveAndOpen => {
                self.flush();
            }
            Operation::Reload => self.reload(),
            Operation::Reset => self.reset(),
        }
    }

    pub fn complete(&mut self, job: DocumentJob) -> bool {
        let DocumentJob {
            operation,
            started,
            snapshot: result,
        } = job;
        let changed = operation != Operation::Check
            || result.generation != self.generation
            || result.error != self.error;
        if operation == Operation::Reset || Arc::ptr_eq(&self.data, &started) {
            *self = result;
            return changed;
        }
        // Edits made during a write are still pending. Their next save must
        // compare against the bytes we just wrote, never an unrelated read.
        if matches!(operation, Operation::Save | Operation::SaveAndOpen) && result.error.is_none() {
            self.original = result.original;
            self.retry = Retry::Ready;
            self.dirty = self.dirty.map(|(_, last)| (last, last));
            self.error = None;
        } else if result.error.is_some() {
            if result.conflicted() {
                self.retry = Retry::Conflict;
            }
            self.error = result.error;
            self.invalid = result.invalid;
        }
        self.observed = result.observed;
        changed
    }

    #[cfg(test)]
    fn tick(&mut self, check_disk: bool) {
        if let Some(op) = self.due(Instant::now(), check_disk) {
            self.perform(op);
        }
    }

    fn reset(&mut self) {
        let mut defaults = Self::new(self.path.clone(), self.kind);
        let result = defaults.load(None).and_then(|_| {
            // Use the bytes seen by the person confirming reset, even when
            // invalid. A later repair must pass the same guard as any save.
            defaults.original = self
                .observed
                .as_ref()
                .context("Cannot reset a file that could not be read")?
                .bytes
                .clone();
            defaults.observed = self.observed.clone();
            defaults.save()
        });
        if let Err(e) = result {
            self.observed = defaults.observed;
            self.error = Some(format!("{e:#}"));
            return;
        }
        defaults.generation = self.generation + 1;
        *self = defaults;
    }

    pub fn has_pending_changes(&self) -> bool {
        self.dirty.is_some()
    }

    pub fn flush(&mut self) -> bool {
        if self.dirty.is_none() {
            return true;
        }
        let previous = std::mem::take(&mut self.retry);
        self.error = self.save().err().map(|e| format!("{e:#}"));
        if self.error.is_some() && !self.conflicted() {
            let delay = match previous {
                Retry::After(_, last) => (last * 2).min(Duration::from_secs(30)),
                _ => Duration::from_secs(1),
            };
            self.retry = Retry::After(Instant::now() + delay, delay);
        }
        self.error.is_none()
    }
    fn save(&mut self) -> Result<()> {
        let dir = self.path.parent().context("Missing settings directory")?;
        fs::create_dir_all(dir)?;
        let bytes = serde_json::to_vec_pretty(self.data.as_ref())?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        let current = read(&self.path);
        self.observed = current.as_ref().ok().cloned();
        if current?.bytes != self.original {
            self.retry = Retry::Conflict;
            anyhow::bail!(
                "File changed on disk. Reload to discard edits or restore the original file to retry."
            );
        }
        if self.migration == Migration::NeedsBackup {
            let original = self
                .original
                .as_deref()
                .context("Missing migration source")?;
            let mut backup = tempfile::NamedTempFile::new_in(dir)?;
            backup.write_all(original)?;
            backup.as_file().sync_all()?;
            let first = dir.join("config.bak.1.json");
            if first.try_exists()? {
                ensure!(first.is_file(), "Expected a file at {}", first.display());
                fs::rename(&first, dir.join("config.bak.2.json"))?;
            }
            backup.persist(first)?;
            self.migration = Migration::NeedsCommit;
        }
        if self.original.is_some() {
            tmp.persist(&self.path)?;
        } else {
            tmp.persist_noclobber(&self.path)?;
        }
        self.migration = Migration::None;
        self.original = Some(bytes.into());
        self.observed = Some(DiskSnapshot {
            bytes: self.original.clone(),
        });
        self.dirty = None;
        self.invalid = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::{intiface::config::new_output, links::new_link, vrchat::config::TOUCH};
    use crate::tests::configured;
    use serde_json::json;
    #[test]
    fn only_beta_is_valid_as_an_explicit_release_channel() {
        let mut config = config::defaults();
        assert!(config.get("releaseChannel").is_none());
        let dir = tempfile::tempdir().unwrap();
        let mut document = Document::open(dir.path(), DocumentKind::Config);
        for bad in [
            json!("stable"),
            json!("auto"),
            json!(null),
            json!(true),
            json!({"beta": null}),
        ] {
            config["releaseChannel"] = bad;
            assert!(document.edit(config.clone()).is_err());
            assert!(document.data.get("releaseChannel").is_none());
        }
    }

    #[test]
    fn invalid_files_block_all_saves() {
        for raw in [
            json!({"version":6}),
            json!({"version":5,"plugins":{},"outputs":[]}),
            configured(json!({"plugin":"vrchat","kind":TOUCH})),
            configured(
                json!({"plugin":"audio","kind":"systemAudio","mutators":[{"kind":"deadZone","level":0}]}),
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("config.json");
            std::fs::write(&path, raw.to_string()).unwrap();
            let mut d = Document::open(dir.path(), DocumentKind::Config);
            assert!(d.invalid);
            assert!(d.edit(config::defaults()).is_err());
            d.tick(true);
            assert_eq!(std::fs::read_to_string(path).unwrap(), raw.to_string());
        }
    }

    #[test]
    fn referenced_plugins_require_settings_on_open_and_reload() {
        for (plugin, kind) in [
            ("intiface", "constant"),
            ("constant", "constant"),
            ("audio", "systemAudio"),
            ("vrchat", TOUCH),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("config.json");
            let mut saved = configured(new_link(kind));
            saved["plugins"]["intiface"]["useIntifaceMdns"] = json!(false);
            let good = saved.to_string();
            fs::write(&path, &good).unwrap();
            let mut live = Document::open(dir.path(), DocumentKind::Config);
            assert!(live.active_settings().is_some());
            saved["plugins"].as_object_mut().unwrap().remove(plugin);
            let incomplete = saved.to_string();
            fs::write(&path, &incomplete).unwrap();
            live.perform(Operation::Check);
            let startup = Document::open(dir.path(), DocumentKind::Config);
            let mut documents = [startup, live];
            for doc in &mut documents {
                assert!(doc.invalid, "{plugin}");
                assert!(
                    doc.error
                        .as_ref()
                        .unwrap()
                        .contains(&format!("plugins.{plugin}"))
                );
                assert!(doc.active_settings().is_none());
                assert!(!doc.has_pending_changes());
                assert!(doc.edit(config::defaults()).is_err());
                doc.tick(true);
            }
            assert_eq!(fs::read_to_string(&path).unwrap(), incomplete);
            assert!(!dir.path().join("config.bak.1.json").exists());

            fs::write(&path, &good).unwrap();
            for doc in &mut documents {
                doc.perform(Operation::Check);
                assert!(doc.active_settings().is_some());
                assert!(!doc.has_pending_changes());
                assert!(doc.error.is_none());
            }
        }
    }

    #[test]
    fn startup_migration_waits_for_a_durable_backup_and_commit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let backup = dir.path().join("config.bak.1.json");
        let mut saved = configured(new_link("constant"));
        saved["plugins"].as_object_mut().unwrap().remove("audio");
        let original = saved.to_string();
        fs::write(&path, &original).unwrap();
        fs::create_dir(&backup).unwrap();
        let mut doc = Document::open(dir.path(), DocumentKind::Config);
        let mut runtime = crate::runtime::Runtime::default();
        runtime.set_config(doc.active_settings());
        assert!(!runtime.outputs_enabled());
        assert!(doc.edit(config::defaults()).is_err());
        assert_eq!(doc.due(Instant::now(), false), Some(Operation::Save));
        assert!(!doc.flush());
        assert!(doc.active_settings().is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert_eq!(doc.due(Instant::now(), true), None);

        fs::remove_dir(&backup).unwrap();
        let Retry::After(retry, _) = doc.retry else {
            panic!("migration did not schedule a retry");
        };
        doc.perform(doc.due(retry, false).unwrap());
        runtime.set_config(doc.active_settings());
        assert!(runtime.outputs_enabled());
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        assert_eq!(runtime.config.document["outputs"], saved["outputs"]);
    }

    #[cfg(windows)]
    #[test]
    fn blocked_migration_replacement_retries_without_rotating_twice() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let first = dir.path().join("config.bak.1.json");
        let second = dir.path().join("config.bak.2.json");
        let mut saved = config::defaults();
        saved["plugins"].as_object_mut().unwrap().remove("audio");
        let original = saved.to_string();
        fs::write(&path, &original).unwrap();
        fs::write(&first, "older").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let mut doc = Document::open(dir.path(), DocumentKind::Config);
        let mut job = doc.begin(Operation::Save);
        job.perform();
        doc.complete(job);
        assert!(doc.error.is_some());
        assert!(doc.active_settings().is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert_eq!(fs::read_to_string(&first).unwrap(), original);
        drop(lock);
        assert!(doc.flush());
        assert!(doc.active_settings().is_some());
        assert_eq!(fs::read_to_string(&second).unwrap(), "older");
        assert_eq!(fs::read_to_string(&first).unwrap(), original);
        assert_eq!(
            *Document::open(dir.path(), DocumentKind::Config).data,
            *doc.data
        );
    }

    #[test]
    fn missing_plugin_sections_are_added_without_replacing_saved_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut saved = config::defaults();
        saved["plugins"]["private"] = json!({"version":4,"extra":[42]});
        saved["plugins"]["vrchat"]["useOscQuery"] = json!(false);
        saved["plugins"].as_object_mut().unwrap().remove("audio");
        let original = saved.to_string();
        fs::write(&path, &original).unwrap();
        let mut doc = Document::open(dir.path(), DocumentKind::Config);
        assert!(!doc.invalid);
        saved["plugins"]["audio"] = config::defaults()["plugins"]["audio"].clone();
        assert_eq!(*doc.data, saved);
        assert!(doc.flush());
        assert_eq!(
            fs::read_to_string(dir.path().join("config.bak.1.json")).unwrap(),
            original
        );
        assert_eq!(
            serde_json::from_slice::<V>(&fs::read(path).unwrap()).unwrap(),
            saved
        );
    }

    #[test]
    fn present_invalid_plugin_sections_are_never_replaced_with_defaults() {
        for section in [
            V::Null,
            json!({"version":99}),
            json!({"version":1,"useOscQuery":false}),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("config.json");
            let mut saved = config::defaults();
            saved["plugins"]["vrchat"] = section;
            saved["plugins"].as_object_mut().unwrap().remove("audio");
            let original = saved.to_string();
            fs::write(&path, &original).unwrap();
            let mut doc = Document::open(dir.path(), DocumentKind::Config);
            assert!(doc.invalid);
            doc.tick(true);
            assert_eq!(fs::read_to_string(path).unwrap(), original);
        }
    }

    #[test]
    fn preserve_extensions_and_refuse_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = Document::open(dir.path(), DocumentKind::Config);
        let first = d.data.clone();
        d.edit(config::defaults()).unwrap();
        assert!(Arc::ptr_eq(&first, &d.data));
        let mut c = (*d.data).clone();
        c["plugins"]["thirdParty"] = json!({"version":5,"extra":[1,true]});
        c["outputs"] = json!([new_output("intiface.0.0")]);
        d.edit(c.clone()).unwrap();
        assert_eq!(*first, config::defaults());
        assert!(d.flush());
        d.reload();
        assert_eq!(*d.data, c);
        d.edit(config::defaults()).unwrap();
        fs::write(&d.path, "broken").unwrap();
        assert!(!d.flush());
        d.reload();
        assert!(d.invalid);
        assert!(d.edit(c).is_err());
        assert_eq!(fs::read_to_string(d.path).unwrap(), "broken");
    }
    #[test]
    fn invalid_reload_keeps_disabled_position_and_recovers_on_original_bytes() {
        use crate::plugins::intiface::devices::devices;
        use crate::runtime::Inputs;
        use crate::tests::fixture;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut config = configured(new_link(TOUCH));
        config["outputs"][0]["enabled"] = json!(false);
        config["plugins"]["intiface"]["useIntifaceMdns"] = json!(false);
        let original = config.to_string();
        fs::write(&path, &original).unwrap();
        let mut doc = Document::open(dir.path(), DocumentKind::Config);
        let settings = doc.settings();
        let generation = doc.generation;
        let raw = fixture(json!({"Position":{"Value":[0,100]}}));
        let mut device = devices(&raw, &settings).unwrap().remove(0);
        let inputs = Inputs::default();
        let now = Instant::now();
        assert!(device.update(&settings, &inputs, now).is_empty());

        for bad in ["{", r#"{"version":6}"#] {
            fs::write(&path, bad).unwrap();
            doc.tick(true);
            assert!(doc.invalid);
            let next = now + Duration::from_millis(67);
            assert!(device.update(&doc.settings(), &inputs, next).is_empty());
            assert!(Arc::ptr_eq(&doc.settings(), &settings));
            assert_eq!(doc.generation, generation);
            assert_eq!(*doc.data, config);
            assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        }
        fs::remove_file(&path).unwrap();
        doc.tick(true);
        assert!(doc.invalid);
        assert!(Arc::ptr_eq(&doc.settings(), &settings));
        assert!(!path.exists());

        fs::write(&path, original).unwrap();
        doc.tick(true);
        assert!(!doc.invalid);
        assert!(doc.error.is_none());
        assert_eq!(doc.generation, generation + 1);
        assert_eq!(*doc.data, config);
    }

    fn with_marker(kind: DocumentKind, value: &str) -> V {
        let mut data = kind.initial();
        match kind {
            DocumentKind::Config => data["plugins"]["vrchat"]["maxLevelParam"] = json!(value),
            DocumentKind::History => {
                data["deviceHistory"][value] = json!({"firstSeen":1,"lastSeen":2});
            }
        }
        data
    }

    #[test]
    fn reset_compares_the_observed_file_even_when_it_was_missing_or_invalid() {
        for kind in [DocumentKind::Config, DocumentKind::History] {
            for initial in [
                None,
                Some("{".into()),
                Some(with_marker(kind, "old").to_string()),
            ] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join(kind.filename());
                if let Some(bytes) = &initial {
                    fs::write(&path, bytes).unwrap();
                }
                let mut doc = Document::open(dir.path(), kind);
                let generation = doc.generation;
                let shown = doc.revision();
                let mut job = doc.begin(Operation::Reset);
                let repaired = with_marker(kind, "repaired").to_string();
                fs::write(&path, &repaired).unwrap();
                job.perform();
                doc.complete(job);
                assert_eq!(fs::read_to_string(&path).unwrap(), repaired);
                assert_eq!(doc.generation, generation);
                assert!(doc.error.is_some());
                assert!(!doc.matches_revision(&shown));

                // A fresh confirmation can recover the same file state.
                if let Some(bytes) = initial {
                    fs::write(&path, bytes).unwrap();
                } else {
                    fs::remove_file(&path).unwrap();
                }
                doc.reload();
                doc.reset();
                assert!(doc.error.is_none(), "{:?}", doc.error);
                assert_eq!(*doc.data, kind.initial());
                assert_eq!(
                    serde_json::from_slice::<V>(&fs::read(path).unwrap()).unwrap(),
                    kind.initial()
                );
            }
        }
    }

    #[test]
    fn reset_excludes_stale_edits_and_allows_changes_to_the_new_document() {
        for kind in [DocumentKind::Config, DocumentKind::History] {
            let dir = tempfile::tempdir().unwrap();
            let mut doc = Document::open(dir.path(), kind);
            let mut old = with_marker(kind, "old");
            if kind == DocumentKind::Config {
                old["outputs"] = json!([new_output("intiface.1.0")]);
            }
            doc.edit(old.clone()).unwrap();
            assert!(doc.flush());
            let mut job = doc.begin(Operation::Reset);
            job.perform();
            let edit = |mut data: V| {
                match kind {
                    DocumentKind::Config => data["releaseChannel"] = json!("beta"),
                    DocumentKind::History => {
                        data["deviceHistory"]["new"] = json!({"firstSeen":3,"lastSeen":4});
                    }
                }
                data
            };
            assert!(doc.edit(edit(old)).is_err());
            doc.complete(job);
            assert!(doc.error.is_none());
            assert!(!doc.resetting());
            assert_eq!(*doc.data, kind.initial());
            doc.edit(edit((*doc.data).clone())).unwrap();
            assert!(doc.flush());
            assert_eq!(*Document::open(dir.path(), kind).data, edit(kind.initial()));
        }
    }

    #[test]
    fn saves_are_debounced_and_preserve_edits_during_disk_io() {
        for kind in [DocumentKind::Config, DocumentKind::History] {
            let dir = tempfile::tempdir().unwrap();
            let mut doc = Document::open(dir.path(), kind);
            let now = Instant::now();
            doc.dirty = Some((now, now + Duration::from_millis(1900)));
            assert_eq!(doc.due(now + Duration::from_millis(1999), true), None);
            assert_eq!(
                doc.due(now + Duration::from_secs(2), false),
                Some(Operation::Save)
            );
            let mut job = doc.begin(Operation::Save);
            let edit = with_marker(kind, "later");
            doc.edit(edit.clone()).unwrap();
            job.perform();
            doc.complete(job);
            assert!(doc.has_pending_changes());
            assert_eq!(*doc.data, edit);
            let last = doc.dirty.unwrap().1;
            assert_eq!(doc.due(last + Duration::from_millis(249), false), None);
            assert_eq!(
                doc.due(last + Duration::from_millis(250), false),
                Some(Operation::Save)
            );
            assert!(doc.flush());
            assert_eq!(*Document::open(dir.path(), kind).data, edit);

            let mut check = doc.begin(Operation::Check);
            fs::write(&doc.path, kind.initial().to_string()).unwrap();
            check.perform();
            doc.edit(with_marker(kind, "newer")).unwrap();
            doc.complete(check);
            assert!(!doc.flush());
            assert!(doc.conflicted());
            assert!(
                doc.due(Instant::now() + Duration::from_secs(60), true)
                    .is_none()
            );
            assert_eq!(*Document::open(dir.path(), kind).data, kind.initial());
        }
    }

    #[cfg(windows)]
    #[test]
    fn temporary_lock_retries_when_idle_or_edited() {
        use std::os::windows::fs::OpenOptionsExt;

        for kind in [DocumentKind::Config, DocumentKind::History] {
            let dir = tempfile::tempdir().unwrap();
            let mut doc = Document::open(dir.path(), kind);
            assert!(doc.flush());
            let lock = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&doc.path)
                .unwrap();
            doc.edit(with_marker(kind, "locked")).unwrap();
            assert!(!doc.flush());
            let Retry::After(at, delay) = doc.retry else {
                panic!()
            };
            assert_eq!(doc.due(at - delay, true), None);
            assert_eq!(doc.due(at, false), Some(Operation::Save));
            assert!(!doc.flush());
            drop(lock);
            let edited = with_marker(kind, "unlocked");
            doc.edit(edited.clone()).unwrap();
            let when = doc.dirty.unwrap().1 + Duration::from_millis(250);
            doc.perform(doc.due(when, false).unwrap());
            assert!(!doc.has_pending_changes());
            assert_eq!(*Document::open(dir.path(), kind).data, edited);
        }
    }

    #[test]
    fn failed_reload_keeps_pending_edits_and_the_original_conflict_check() {
        for kind in [DocumentKind::Config, DocumentKind::History] {
            let dir = tempfile::tempdir().unwrap();
            let mut doc = Document::open(dir.path(), kind);
            assert!(doc.flush());
            let original = fs::read(&doc.path).unwrap();
            let edited = with_marker(kind, "local");
            doc.edit(edited.clone()).unwrap();
            let generation = doc.generation;
            let dirty = doc.dirty;
            fs::write(&doc.path, "{").unwrap();
            assert!(!doc.flush());
            doc.reload();
            assert!(doc.invalid);
            assert_eq!(*doc.data, edited);
            assert_eq!(doc.dirty, dirty);
            assert_eq!(doc.generation, generation);
            assert!(!doc.flush());
            assert_eq!(fs::read_to_string(&doc.path).unwrap(), "{");
            let external = with_marker(kind, "external").to_string();
            fs::write(&doc.path, &external).unwrap();
            doc.tick(true);
            assert!(!doc.flush());
            assert_eq!(fs::read_to_string(&doc.path).unwrap(), external);
            fs::write(&doc.path, original).unwrap();
            assert!(doc.flush());
            assert!(!doc.invalid);
            assert_eq!(*Document::open(dir.path(), kind).data, edited);
        }
    }

    #[test]
    fn failed_reset_never_queues_defaults() {
        for kind in [DocumentKind::Config, DocumentKind::History] {
            let dir = tempfile::tempdir().unwrap();
            let mut doc = Document::open(dir.path(), kind);
            doc.edit(with_marker(kind, "original")).unwrap();
            assert!(doc.flush());
            let original = fs::read(&doc.path).unwrap();
            let edited = with_marker(kind, "local");
            doc.edit(edited.clone()).unwrap();
            let generation = doc.generation;
            let dirty = doc.dirty;
            let settings = doc.settings.clone();

            // Deny replacement on Windows. Elsewhere use a file as the parent.
            #[cfg(windows)]
            let lock = {
                use std::os::windows::fs::OpenOptionsExt;
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(&doc.path)
                    .unwrap()
            };
            #[cfg(not(windows))]
            doc.path.push("unwritable");
            let mut job = doc.begin(Operation::Reset);
            job.perform();
            doc.complete(job);
            assert!(!doc.resetting());
            #[cfg(windows)]
            drop(lock);
            #[cfg(not(windows))]
            doc.path.pop();
            assert!(doc.error.is_some());
            assert_eq!(fs::read(&doc.path).unwrap(), original);
            assert_eq!(*doc.data, edited);
            assert_eq!(doc.generation, generation);
            assert_eq!(doc.dirty, dirty);
            if let Some(settings) = settings {
                assert!(Arc::ptr_eq(&doc.settings(), &settings));
            }
            assert!(doc.flush());
            assert_eq!(*Document::open(dir.path(), kind).data, edited);
            doc.reset();
            assert!(doc.error.is_none());
            assert_eq!(doc.generation, generation + 1);
            assert_eq!(*Document::open(dir.path(), kind).data, kind.initial());
        }
    }

    #[test]
    fn malformed_edits_preserve_the_document_and_runtime_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::open(dir.path(), DocumentKind::Config);
        let mut original = configured(new_link(TOUCH));
        original["outputs"][0]["links"][0]["enabled"] = json!(false);
        doc.edit(original.clone()).unwrap();
        assert!(doc.flush());
        let settings = doc.settings();
        let on_disk = fs::read(&doc.path).unwrap();
        for (pointer, bad) in [
            ("/plugins/vrchat/useOscQuery", json!("false")),
            ("/plugins/vrchat/oscProxy", json!([false])),
            ("/plugins/vrchat/maxLevelParam", V::Null),
            ("/plugins/intiface/intifaceAddress", json!(12345)),
            ("/plugins/constant", json!([1])),
            ("/outputs/0/enabled", V::Null),
            ("/outputs/0/preferLinear", json!(0)),
            ("/outputs/0/updatesPerSecond", V::Null),
            ("/outputs/0/linear", json!([])),
            ("/outputs/0/linear", json!({"maxa":"fast"})),
            ("/outputs/0/links/0/hands", json!(["movement", false, true])),
            ("/outputs/0/links/0/hands/mode", json!({"off":null})),
            ("/outputs/0/links/0/hands/mode", json!("invalid")),
            ("/outputs/0/links/0/filter/exclude", json!([1])),
            (
                "/outputs/0/links/0/mutators",
                json!([{"kind":"scale","scale":null}]),
            ),
        ] {
            let mut next = original.clone();
            let (parent, key) = pointer.rsplit_once('/').unwrap();
            next.pointer_mut(parent).unwrap()[key] = bad;
            assert!(doc.edit(next).is_err(), "{pointer}");
            assert!(Arc::ptr_eq(&doc.settings(), &settings));
            assert_eq!(*doc.data, original);
        }
        assert!(doc.flush());
        assert_eq!(fs::read(&doc.path).unwrap(), on_disk);
    }

    #[test]
    fn edits_keep_sparse_fields_and_unavailable_plugins_losslessly() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::open(dir.path(), DocumentKind::Config);
        let mut original = configured(new_link(TOUCH));
        original["plugins"]["vrchat"]["future"] = json!({"nested":null});
        let output = &mut original["outputs"][0];
        output["linear"] = json!({"min":0.2,"future":false});
        output["links"][0]["future"] = json!([1, 2]);
        output["links"].as_array_mut().unwrap().push(json!({
            "plugin":"custom", "kind":"constant", "payload":[null,{"x":42}]
        }));
        doc.edit(original.clone()).unwrap();
        assert!(doc.flush());
        doc.reload();
        assert!(!doc.invalid);
        assert_eq!(
            doc.settings()
                .outputs
                .intiface
                .get("intiface.0.0")
                .linear
                .max_velocity,
            3.
        );
        let mut next = (*doc.data).clone();
        next["plugins"]["vrchat"]["useOscQuery"] = json!(false);
        doc.edit(next).unwrap();
        assert!(doc.flush());
        original["plugins"]["vrchat"]["useOscQuery"] = json!(false);
        assert_eq!(
            fs::read(&doc.path).unwrap(),
            serde_json::to_vec_pretty(&original).unwrap()
        );
    }

    #[test]
    fn upgrade_backs_up_original() {
        let dir = tempfile::tempdir().unwrap();
        let old = json!({"version":1,"oscProxy":[],"outputs":[{"id":"a","links":[{
            "kind":TOUCH,"mutators":[],"filter":{"include":[],"exclude":[]}
        }]}]})
        .to_string();
        fs::write(dir.path().join("config.json"), &old).unwrap();
        let mut d = Document::open(dir.path(), DocumentKind::Config);
        assert_eq!(d.data["outputs"][0]["links"][0], new_link(TOUCH));
        assert!(d.flush());
        assert_eq!(
            fs::read_to_string(dir.path().join("config.bak.1.json")).unwrap(),
            old
        );
    }
}
