mod diagnostics;
pub(crate) mod discovery;
mod settings;
mod workers;

pub use diagnostics::Probe;
pub use discovery::Browser;
pub use workers::{Services, start};

pub use crate::plugins::Inputs;
use crate::plugins::{self, OutputState, Views};
use serde_json::Value as V;
pub use settings::Settings;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Shared = Arc<Mutex<Runtime>>;

pub struct Seen {
    pub plugin: &'static str,
    pub id: String,
    pub selection: Arc<V>,
    pub time: u64,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Default)]
pub struct Runtime {
    pub update_watch: crate::update::Watch,
    pub update: Option<crate::update::Update>,
    pub install: bool,
    pub config: Arc<Settings>,
    pub quit: bool,
    pub inputs: Inputs,
    pub outputs: OutputState,
    pub level_updates: Option<async_channel::Sender<()>>,
    pub logs: VecDeque<String>,
    pub seen: Vec<Seen>,
    pub log_revision: u64,
}

#[derive(Default, Clone, PartialEq)]
pub struct Snapshot {
    pub update: Option<crate::update::Status>,
    pub views: Views,
    pub logs: String,
    request: Option<SnapshotRequest>,
    log_revision: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SnapshotRequest {
    Home,
    Parameters,
    Logs,
}

impl Runtime {
    pub fn set_config(&mut self, settings: Arc<Settings>, invalid: bool) {
        let channel = (!invalid).then_some(settings.release_channel);
        if self.update_watch.set_channel(channel) {
            self.update = None;
            self.install = false;
        }
        self.config = settings;
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        if self.logs.len() >= 1000 {
            self.logs.pop_front();
        }
        self.logs.push_back(format!("{}  {}", now(), msg.into()));
        self.log_revision += 1;
    }

    pub fn changed(&self, request: SnapshotRequest, previous: &Snapshot) -> bool {
        if previous.request != Some(request) {
            return true;
        }
        if request == SnapshotRequest::Logs {
            return self.log_revision != previous.log_revision;
        }
        if request == SnapshotRequest::Home
            && self.update.as_ref().map(|u| &u.status) != previous.update.as_ref()
        {
            return true;
        }
        plugins::ALL
            .iter()
            .any(|p| p.view_changed(self, request, &previous.views))
    }

    pub fn snapshot(&self, request: SnapshotRequest) -> Snapshot {
        let mut snapshot = Snapshot {
            request: Some(request),
            ..Default::default()
        };
        if request == SnapshotRequest::Logs {
            snapshot.log_revision = self.log_revision;
            for line in &self.logs {
                if !snapshot.logs.is_empty() {
                    snapshot.logs.push('\n');
                }
                snapshot.logs.push_str(line);
            }
            return snapshot;
        }
        if request == SnapshotRequest::Home {
            snapshot.update = self.update.as_ref().map(|u| u.status.clone());
        }
        for plugin in plugins::ALL {
            plugin.snapshot(self, request, &mut snapshot.views);
        }
        snapshot
    }

    pub fn refresh_levels(&self, snapshot: &mut Snapshot) -> bool {
        let mut changed = false;
        for output in plugins::outputs() {
            changed |= output.refresh_levels(self, &mut snapshot.views);
        }
        changed
    }

    pub fn max_level(&self) -> f64 {
        plugins::outputs()
            .map(|output| output.max_level(self))
            .fold(0., f64::max)
    }

    pub fn uses_input(&self, plugin: &str) -> bool {
        plugins::outputs().any(|output| output.uses_input(self, plugin))
    }

    pub fn notify_levels(&self) {
        if let Some(updates) = &self.level_updates {
            // Never wait for the UI. One pending wake covers all newer samples.
            let _ = updates.try_send(());
        }
    }
}

#[cfg(test)]
mod tests;
