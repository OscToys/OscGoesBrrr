use super::{Intiface, devices::Controller};
use crate::plugins::Plugin;
use crate::runtime::{Runtime, Seen, now};
use serde_json::Value as V;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Instant,
};

#[derive(Default)]
pub struct State {
    pub uri: Option<String>,
    pub servers: Vec<String>,
    pub off_subnet: bool,
    pub devices: Vec<Controller>,
}

#[derive(Default, Clone, PartialEq)]
pub struct OutputSnapshot {
    pub selection: Arc<V>,
    pub level: f64,
    pub link_levels: Vec<f64>,
}

impl OutputSnapshot {
    fn same_device(&self, device: &Controller) -> bool {
        Arc::ptr_eq(&self.selection, &device.selection)
    }

    fn levels_changed(&self, device: &Controller) -> bool {
        self.level != device.level || self.link_levels != device.links
    }
}

#[derive(Default, Clone, PartialEq)]
pub struct Status {
    pub uri: Option<String>,
    pub off_subnet: bool,
    pub outputs: BTreeMap<String, OutputSnapshot>,
}

impl Intiface {
    pub(crate) fn tick(state: &mut Runtime) -> Vec<V> {
        let mut commands = Vec::new();
        let time = Instant::now();
        for device in &mut state.outputs.intiface.devices {
            commands.extend(device.update(&state.config, &state.inputs, time));
        }
        if !state.outputs.intiface.devices.is_empty() {
            state.notify_levels();
        }
        commands
    }

    // Refresh motion, routes and readings with each list. Carry command state
    // only across consecutive observations of a feature in this session.
    pub fn replace_devices(state: &mut Runtime, uri: &str, mut devices: Vec<Controller>) -> bool {
        let session = &mut state.outputs.intiface;
        let connected = session.uri.as_deref() != Some(uri);
        if connected {
            session.uri = Some(uri.into());
        } else {
            let mut previous: HashMap<_, _> = session
                .devices
                .iter()
                .map(|device| (device.id.as_str(), device))
                .collect();
            for device in &mut devices {
                if let Some(old) = previous.remove(device.id.as_str()) {
                    device.resume_commands(old);
                }
            }
        }
        let time = now();
        state.seen.extend(devices.iter().map(|d| Seen {
            plugin: Intiface.id(),
            id: d.id.clone(),
            selection: d.selection.clone(),
            time,
        }));
        session.devices = devices;
        state.reset_levels();
        connected
    }

    pub(crate) fn disconnect(state: &mut Runtime) -> bool {
        let session = &mut state.outputs.intiface;
        session.devices.clear();
        let connected = session.uri.take().is_some();
        state.reset_levels();
        connected
    }
}

impl State {
    // Compare small live meter values before cloning. Device metadata is
    // shared until the next DeviceList or output mode change.
    pub fn changed(&self, previous: &Status) -> bool {
        self.uri != previous.uri
            || self.off_subnet != previous.off_subnet
            || self.devices.len() != previous.outputs.len()
            || self.devices.iter().any(|d| {
                previous
                    .outputs
                    .get(&d.id)
                    .is_none_or(|output| !output.same_device(d) || output.levels_changed(d))
            })
    }

    pub fn snapshot(&self) -> Status {
        let outputs = self
            .devices
            .iter()
            .map(|d| {
                (
                    d.id.clone(),
                    OutputSnapshot {
                        selection: d.selection.clone(),
                        level: d.level,
                        link_levels: d.links.clone(),
                    },
                )
            })
            .collect();
        Status {
            uri: self.uri.clone(),
            off_subnet: self.off_subnet,
            outputs,
        }
    }

    // Keep metadata, diagnostics and device discovery on the normal snapshot path.
    pub fn refresh_levels(&self, snapshot: &mut Status) -> bool {
        let mut changed = false;
        for d in &self.devices {
            if let Some(output) = snapshot.outputs.get_mut(&d.id)
                && output.same_device(d)
                && output.levels_changed(d)
            {
                output.level = d.level;
                output.link_levels.clone_from(&d.links);
                changed = true;
            }
        }
        changed
    }
}

#[test]
fn repeated_device_lists_only_signal_one_connection_per_session() {
    let mut state = Runtime::default();
    assert!(Intiface::replace_devices(&mut state, "first", vec![]));
    assert!(!Intiface::replace_devices(
        &mut state,
        "first",
        vec![Controller::default()]
    ));
    assert_eq!(state.outputs.intiface.devices.len(), 1);
    assert_eq!(state.seen.len(), 1);
    assert_eq!(state.seen[0].plugin, Intiface.id());
    assert!(Intiface::disconnect(&mut state));
    assert!(state.outputs.intiface.devices.is_empty());
    assert!(Intiface::replace_devices(&mut state, "first", vec![]));
    assert!(Intiface::replace_devices(&mut state, "second", vec![]));
}
