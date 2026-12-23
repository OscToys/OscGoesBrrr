use super::logs::LogCursor;

#[derive(Clone, Debug, PartialEq)]
pub enum Warning {
    OscDisabled,
    SelfDisabled,
    Restricted,
    Logging,
    NoLogs,
    OscStartup(String),
    Outdated,
    HapticsDisabled,
}

#[derive(Default, Clone, PartialEq)]
pub struct Diagnostics {
    pub port: Option<u16>,
    pub directories: Vec<String>,
    pub warnings: Vec<Warning>,
}

#[derive(Default)]
pub struct Scanner {
    logs: LogCursor,
}

impl Scanner {
    pub fn scan(&mut self, directory: &str) -> Diagnostics {
        let mut warnings = settings_warnings();
        let logs = self.logs.scan(directory);
        if !logs.found {
            warnings.push(Warning::NoLogs);
        }
        if let Some(reason) = logs.failure {
            warnings.push(Warning::OscStartup(reason));
        }
        Diagnostics {
            port: logs.port,
            directories: logs.directories,
            warnings,
        }
    }
}

#[cfg(not(windows))]
fn settings_warnings() -> Vec<Warning> {
    Vec::new()
}

#[cfg(windows)]
fn settings_warnings() -> Vec<Warning> {
    let mut warnings = vec![];
    if !cfg!(test)
        && let Ok(key) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\VRChat\VRChat")
    {
        let keys: Vec<_> = key.enum_values().flatten().map(|(k, _)| k).collect();
        for (name, expected, msg) in [
            ("ui.settings.osc", 1, Warning::OscDisabled),
            ("vrc_av_interact_self", 1, Warning::SelfDisabled),
            ("vrc_av_interact_level", 2, Warning::Restricted),
            ("logging_enabled", 1, Warning::Logging),
        ] {
            if let Some(k) = keys.iter().find(|k| {
                k.eq_ignore_ascii_case(name) || k.to_lowercase().starts_with(&format!("{name}_h"))
            }) && key.get_value::<u32, _>(k).ok() != Some(expected)
            {
                warnings.push(msg);
            }
        }
    }
    warnings
}

#[test]
fn changing_log_directories_clears_the_old_port_and_failure() {
    let first = tempfile::tempdir().unwrap();
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(
        first.path().join("output_log_1.txt"),
        "of type OSCQuery on 4567\nCould not Start OSC\n",
    )
    .unwrap();
    let mut scanner = Scanner::default();
    let previous = scanner.scan(first.path().to_str().unwrap());
    assert_eq!(previous.port, Some(4567));
    assert_eq!(
        previous.warnings,
        [Warning::OscStartup("Could not Start OSC".into())]
    );
    let next = scanner.scan(empty.path().to_str().unwrap());
    assert_eq!(next.port, None);
    assert_eq!(next.warnings, [Warning::NoLogs]);
}
