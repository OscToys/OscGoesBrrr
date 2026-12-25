//! Scan without holding the runtime lock. Publish a batch only if all its
//! targets still match the settings that were used to start the scan.
use super::{Runtime, Settings, Shared};
use crate::plugins::PluginSettings;
use std::{
    net::IpAddr,
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Traffic {
    pub osc: u64,
    pub commands: u64,
    pub rejected: u64,
    pub last_rejected: Option<IpAddr>,
}

const REPORT_INTERVAL: Duration = Duration::from_secs(15);

fn report(state: &mut Runtime, since: &mut Instant, now: Instant) {
    let elapsed = now.duration_since(*since);
    if elapsed < REPORT_INTERVAL {
        return;
    }
    *since = now;
    let Traffic {
        osc,
        commands,
        rejected,
        last_rejected,
    } = std::mem::take(&mut state.traffic);
    if osc != 0
        || commands != 0
        || state.inputs.osc.active()
        || state.outputs.intiface.uri.is_some()
    {
        state.log(format!(
            "Last {}s: received {osc} OSC messages, sent {commands} Intiface output commands",
            elapsed.as_secs()
        ));
    }
    if let Some(ip) = last_rejected {
        state.log(format!(
            "Ignored {rejected} OSC packets from nonlocal sources, most recently {ip}"
        ));
    }
}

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
    let mut since = Instant::now();
    loop {
        let config = {
            let mut s = state.lock().unwrap();
            if s.quit {
                return;
            }
            report(&mut s, &mut since, Instant::now());
            s.config.clone()
        };
        if !scan(&state, &config, &mut probes) {
            continue;
        }
        for _ in 0..50 {
            thread::park_timeout(Duration::from_millis(100));
            let mut s = state.lock().unwrap();
            report(&mut s, &mut since, Instant::now());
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
    fn traffic_is_counted_once_and_includes_idle_connections() {
        let mut s = Runtime::default();
        s.traffic.osc = 42;
        s.traffic.commands = 15;
        s.outputs.intiface.uri = Some("test".into());
        let start = Instant::now();
        let mut since = start;
        report(&mut s, &mut since, start + Duration::from_secs(14));
        assert!(s.logs.is_empty());
        report(&mut s, &mut since, start + REPORT_INTERVAL);
        report(&mut s, &mut since, start + REPORT_INTERVAL * 2);
        assert!(s.logs[0].contains("42 OSC messages, sent 15 Intiface"));
        assert!(s.logs[1].contains("0 OSC messages, sent 0 Intiface"));
        assert_eq!(s.logs[0].as_bytes()[4], b'-');
        assert_eq!(s.logs[0].as_bytes()[13], b':');
    }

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
