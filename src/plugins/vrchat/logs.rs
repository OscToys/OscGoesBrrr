//! Find the active VRChat log and read only complete, newly appended lines.
use std::{
    fs,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::PathBuf,
    sync::LazyLock,
    time::SystemTime,
};

fn display_directory(path: &std::path::Path) -> String {
    static PROFILE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)((?:^|[\\/])Users[\\/])[^\\/]+").unwrap());
    PROFILE
        .replace_all(&path.to_string_lossy(), "$1***")
        .into_owned()
}

#[derive(Default)]
pub(super) struct LogCursor {
    path: PathBuf,
    created: Option<SystemTime>,
    modified: Option<SystemTime>,
    len: u64,
    offset: u64,
    port: Option<u16>,
    failure: Option<String>,
}

impl LogCursor {
    fn read(&mut self, path: PathBuf) -> std::io::Result<()> {
        let mut file = fs::File::open(&path)?;
        let metadata = file.metadata()?;
        let created = metadata.created().ok();
        let modified = metadata.modified().ok();
        let len = metadata.len();
        if self.path != path
            || self.created != created
            || len < self.len
            || (len == self.len && modified != self.modified)
        {
            *self = Self {
                path,
                created,
                ..Default::default()
            };
        } else if len == self.len {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut reader = BufReader::new(file);
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            let count = reader.read_until(b'\n', &mut bytes)?;
            // A writer can split a port number across two reads. Revisit
            // the entire unfinished line on the next pass.
            if bytes.last() != Some(&b'\n') {
                break;
            }
            self.offset += count as u64;
            let line = String::from_utf8_lossy(&bytes);
            if let Some((_, after)) = line.split_once("of type OSCQuery on ") {
                self.port = after
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|p| p.parse().ok());
            }
            if line.contains("Could not Start OSC") {
                self.failure = Some(line.trim_end().to_string());
            }
        }
        self.modified = modified;
        self.len = len;
        Ok(())
    }
}

fn log_dirs(custom: &str) -> Vec<PathBuf> {
    if !custom.is_empty() {
        return vec![custom.into()];
    }
    if cfg!(windows) {
        return dirs::config_dir()
            .map(|p| p.join("../LocalLow/VRChat/VRChat"))
            .into_iter()
            .collect();
    }
    dirs::home_dir().map(steam_log_dirs).unwrap_or_default()
}

fn steam_log_dirs(home: PathBuf) -> Vec<PathBuf> {
    let mut dirs = vec![];
    let library = regex::Regex::new(r#""path"\s*"([^"]+)""#).unwrap();
    for root in [
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ".local/share/Steam",
        ".steam/steam",
    ] {
        let steam = home.join(root);
        let content =
            fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        for path in library
            .captures_iter(&content)
            .map(|m| PathBuf::from(&m[1]))
            .chain([steam])
        {
            dirs.push(path.join("steamapps/compatdata/438100/pfx/drive_c/users/steamuser/AppData/LocalLow/VRChat/VRChat"));
        }
    }
    dirs
}

pub(super) struct LogStatus {
    pub directories: Vec<String>,
    pub found: bool,
    pub port: Option<u16>,
    pub failure: Option<String>,
}

impl LogCursor {
    pub fn scan(&mut self, custom: &str) -> LogStatus {
        let dirs: Vec<_> = log_dirs(custom)
            .into_iter()
            .filter(|d| d.is_dir())
            .collect();
        let file = dirs
            .iter()
            .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
            .filter(|e| e.file_name().to_string_lossy().starts_with("output_log"))
            .filter_map(|entry| {
                let metadata = entry.metadata().ok()?;
                metadata
                    .is_file()
                    .then(|| (metadata.modified().ok(), entry.path()))
            })
            .max_by_key(|(modified, _)| *modified)
            .map(|(_, path)| path);
        let found = file.is_some_and(|path| self.read(path).is_ok());
        if !found {
            *self = Self::default();
        }
        LogStatus {
            directories: dirs.iter().map(|d| display_directory(d)).collect(),
            found,
            port: self.port,
            failure: self.failure.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, time::Instant};

    #[test]
    fn display_paths_mask_only_the_profile_component() {
        use std::path::Path;
        for (path, expected) in [
            (r"C:\Users\Example\Logs", r"C:\Users\***\Logs"),
            ("D:/users/テスト/VRChat", "D:/users/***/VRChat"),
            ("/Users/name", "/Users/***"),
            ("D:/TestUsers/Logs", "D:/TestUsers/Logs"),
        ] {
            assert_eq!(display_directory(Path::new(path)), expected);
        }
    }

    #[test]
    fn diagnostics_mask_profile_names_after_scanning_the_real_directory() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("Users").join("TestAccount").join("VRChat");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("output_log_1.txt"), "of type OSCQuery on 4567\n").unwrap();
        let mut cursor = LogCursor::default();
        let result = cursor.scan(logs.to_str().unwrap());
        let dirs = result.directories;
        let port = result.port;
        assert_eq!(port, Some(4567));
        assert!(!dirs[0].contains("TestAccount"));
        assert!(dirs[0].replace('\\', "/").ends_with("Users/***/VRChat"));
    }

    #[test]
    fn log_directories_do_not_hide_regular_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("output_log_1.txt");
        fs::write(&file, "of type OSCQuery on 4556\n").unwrap();
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        fs::create_dir(dir.path().join("output_log_archive")).unwrap();
        let mut cursor = LogCursor::default();
        assert_eq!(cursor.scan(dir.path().to_str().unwrap()).port, Some(4556));
    }

    #[test]
    fn synthetic_log_scan() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("output_log_1.txt");
        let mut data = "unrelated status updates in a synthetic fixture\n".repeat(90000);
        data.push_str("of type OSCQuery on 4567\n");
        fs::write(&path, data).unwrap();
        let custom = dir.path().to_str().unwrap();
        let mut cursor = LogCursor::default();
        let start = Instant::now();
        assert_eq!(cursor.scan(custom).port, Some(4567));
        let first = start.elapsed();
        let start = Instant::now();
        for _ in 0..4 {
            assert_eq!(cursor.scan(custom).port, Some(4567));
        }
        println!(
            "Synthetic log first {first:?}, four unchanged {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn proton_paths_include_secondary_and_flatpak_libraries() {
        let home = tempfile::tempdir().unwrap();
        let root = home
            .path()
            .join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
        let external = home.path().join("Second Library");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        let vdf = format!(
            r#""libraryfolders" {{ "1" {{ "path" "{}" }} }}"#,
            external.display()
        );
        fs::write(root.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
        let dirs = steam_log_dirs(home.path().to_owned());
        for library in [root, external] {
            assert!(dirs.contains(&library.join("steamapps/compatdata/438100/pfx/drive_c/users/steamuser/AppData/LocalLow/VRChat/VRChat")));
        }
    }

    #[test]
    fn append_truncate_rotate_and_switch_directories() {
        let first = tempfile::tempdir().unwrap();
        let next = tempfile::tempdir().unwrap();
        let custom = first.path().to_str().unwrap();
        let path = first.path().join("output_log_1.txt");
        let mut cursor = LogCursor::default();
        fs::write(&path, "Could not Start OSC\nof type OSCQuery on 12").unwrap();
        let LogStatus { port, failure, .. } = cursor.scan(custom);
        assert_eq!(port, None);
        assert_eq!(failure.as_deref(), Some("Could not Start OSC"));
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "34").unwrap();
        drop(file);
        assert_eq!(cursor.scan(custom).port, Some(1234));
        fs::write(&path, "short\n").unwrap();
        let LogStatus { port, failure, .. } = cursor.scan(custom);
        assert_eq!(port, None);
        assert!(failure.is_none());
        fs::rename(&path, first.path().join("previous")).unwrap();
        fs::write(
            first.path().join("output_log_2.txt"),
            "of type OSCQuery on 9876\n",
        )
        .unwrap();
        assert_eq!(cursor.scan(custom).port, Some(9876));
        assert_eq!(cursor.scan(next.path().to_str().unwrap()).port, None);
    }
}
