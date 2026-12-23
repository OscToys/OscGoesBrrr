//! Scan without holding the runtime lock. Publish a batch only if all its
//! targets still match the settings that were used to start the scan.
use super::{Runtime, Settings, Shared};
use crate::plugins::PluginSettings;
use std::{thread, time::Duration};

type Update = Box<dyn FnOnce(&mut Runtime)>;

pub struct Probe {
    same_target: fn(&PluginSettings, &PluginSettings) -> bool,
    scan: Box<dyn FnMut(&PluginSettings) -> Update + Send>,
}

impl Probe {
    pub fn new<T: 'static>(
        same_target: fn(&PluginSettings, &PluginSettings) -> bool,
        mut scan: impl FnMut(&PluginSettings) -> T + Send + 'static,
        publish: fn(&mut Runtime, T),
    ) -> Self {
        Self {
            same_target,
            scan: Box::new(move |settings| {
                let result = scan(settings);
                Box::new(move |state| publish(state, result))
            }),
        }
    }
}

fn same_targets(probes: &[Probe], a: &Settings, b: &Settings) -> bool {
    std::ptr::eq(a, b)
        || probes
            .iter()
            .all(|p| (p.same_target)(&a.plugins, &b.plugins))
}

fn scan(state: &Shared, config: &Settings, probes: &mut [Probe]) -> bool {
    let updates: Vec<_> = probes
        .iter_mut()
        .map(|p| (p.scan)(&config.plugins))
        .collect();
    let mut s = state.lock().unwrap();
    if !same_targets(probes, &s.config, config) {
        return false;
    }
    for publish in updates {
        publish(&mut s);
    }
    true
}

pub(super) fn run(state: Shared, mut probes: Vec<Probe>) {
    loop {
        let config = {
            let s = state.lock().unwrap();
            if s.quit {
                return;
            }
            s.config.clone()
        };
        if !scan(&state, &config, &mut probes) {
            continue;
        }
        for _ in 0..50 {
            thread::park_timeout(Duration::from_millis(100));
            let s = state.lock().unwrap();
            if s.quit || !same_targets(&probes, &s.config, &config) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn discard_results_when_the_target_changes_during_io() {
        let state = Shared::default();
        let original = state.lock().unwrap().config.clone();
        let shared = state.clone();
        let mut probes = [Probe::new(
            |a, b| a.vrchat.vrc_config_dir == b.vrchat.vrc_config_dir,
            move |settings| {
                // Editing a target during a scan must neither block nor publish stale data.
                let mut data = crate::config::defaults();
                data["plugins"]["vrchat"]["vrcConfigDir"] = json!("new");
                shared.try_lock().unwrap().config = Arc::new(Settings::new(&data));
                settings.vrchat.vrc_config_dir.clone()
            },
            |runtime, result| runtime.log(result),
        )];
        assert!(!scan(&state, &original, &mut probes));
        let current = state.lock().unwrap().config.clone();
        assert!(scan(&state, &current, &mut probes));
        let s = state.lock().unwrap();
        assert_eq!(s.logs.len(), 1);
        assert!(s.logs[0].ends_with("new"));
    }
}
