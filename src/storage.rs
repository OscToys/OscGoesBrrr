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
    let portable = env::args().any(|v| v == "--portable")
        || exe.file_stem().is_some_and(|s| {
            s.to_string_lossy()
                .to_ascii_lowercase()
                .contains("-portable")
        });
    env::var_os("PORTABLE_EXECUTABLE_FILE")
        .map(PathBuf::from)
        .or_else(|| portable.then(|| exe.to_owned()))
}

#[derive(Clone, Copy, PartialEq)]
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

pub struct Document {
    pub path: PathBuf,
    // Rendering borrows a snapshot. Only a validated change replaces it.
    pub data: Arc<V>,
    settings: Option<Arc<Settings>>,
    pub error: Option<String>,
    pub invalid: bool,
    pub generation: u64,
    original: Option<Vec<u8>>,
    dirty: Option<Instant>,
    kind: DocumentKind,
    backup: bool,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl Document {
    pub fn open(dir: &Path, kind: DocumentKind) -> Self {
        let mut this = Self {
            path: dir.join(kind.filename()),
            data: kind.initial().into(),
            settings: None,
            original: None,
            dirty: None,
            backup: false,
            invalid: false,
            error: None,
            generation: 0,
            kind,
        };
        this.reload();
        this
    }
    pub fn reload(&mut self) {
        self.generation += 1;
        self.dirty = None;
        self.error = None;
        self.backup = false;
        self.invalid = false;
        if let Err(e) = self.load() {
            self.invalid = true;
            self.settings = None;
            self.data = self.kind.initial().into();
            self.error = Some(format!("{e:#}"));
        }
    }
    fn load(&mut self) -> Result<()> {
        self.original = read(&self.path)?;
        let raw = match &self.original {
            None => self.kind.initial(),
            Some(b) => serde_json::from_slice(b)?,
        };
        let next = match self.kind {
            DocumentKind::History => raw.clone(),
            DocumentKind::Config => {
                let upgraded = config::upgrade_config(raw.clone())?;
                self.backup =
                    raw["version"] != upgraded["version"] || raw["plugins"] != upgraded["plugins"];
                upgraded
            }
        };
        self.accept(next, true)?;
        if self.original.is_none() || *self.data != raw {
            self.mark();
        }
        Ok(())
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings.clone().unwrap_or_default()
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
        ensure!(!self.invalid, "Cannot edit an invalid file");
        if *self.data == next || !self.accept(next, false)? {
            return Ok(false);
        }
        self.mark();
        Ok(true)
    }
    fn mark(&mut self) {
        self.dirty.get_or_insert_with(Instant::now);
    }
    pub fn tick(&mut self, check_disk: bool) {
        if self
            .dirty
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(250))
            && self.error.is_none()
        {
            self.flush();
        }
        if check_disk && self.dirty.is_none() && read(&self.path).is_ok_and(|b| b != self.original)
        {
            self.reload();
        }
    }
    pub fn reset(&mut self) {
        self.settings = None;
        self.data = self.kind.initial().into();
        self.generation += 1;
        self.invalid = false;
        self.backup = false;
        self.mark();
        self.error = self.save(true).err().map(|e| format!("{e:#}"));
    }
    pub fn flush(&mut self) -> bool {
        if self.dirty.is_none() {
            return true;
        }
        self.error = self.save(false).err().map(|e| format!("{e:#}"));
        self.error.is_none()
    }
    fn save(&mut self, reset: bool) -> Result<()> {
        ensure!(!self.invalid, "Invalid file");
        let dir = self.path.parent().context("Missing settings directory")?;
        fs::create_dir_all(dir)?;
        let bytes = serde_json::to_vec_pretty(self.data.as_ref())?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        if !reset {
            ensure!(
                read(&self.path)? == self.original,
                "File changed on disk. Reload to discard edits or restore the original file to retry."
            );
            if self.backup {
                let first = dir.join("config.bak.1.json");
                if first.try_exists()? {
                    fs::rename(&first, dir.join("config.bak.2.json"))?;
                }
                fs::copy(&self.path, first)?;
                self.backup = false;
            }
        }
        tmp.persist(&self.path)?;
        self.original = Some(bytes);
        self.dirty = None;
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
