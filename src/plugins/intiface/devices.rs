use super::outputs::LinearSettings;
use crate::{
    config::{Object, decode},
    routing::Router,
    runtime::{Inputs, Settings},
};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value as V, json};
use std::collections::HashMap;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Device {
    device_index: u32,
    #[serde(rename = "DeviceName")]
    _name: String,
    #[serde(default, rename = "DeviceDisplayName")]
    _display_name: String,
    device_features: HashMap<String, Object<Feature>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Feature {
    feature_index: u32,
    #[serde(rename = "FeatureDescription")]
    _description: String,
    output: Option<HashMap<String, Object<Capability>>>,
}

#[derive(Deserialize)]
struct Capability {
    #[serde(default = "unit_range", rename = "Value")]
    value: [i32; 2],
    #[serde(default, rename = "Duration")]
    _duration: [i32; 2],
}

fn unit_range() -> [i32; 2] {
    [0, 1]
}

#[derive(Deserialize)]
struct Selection {
    #[serde(rename = "device")]
    _device: Object<Device>,
    #[serde(rename = "feature")]
    _feature: Object<Feature>,
    #[serde(rename = "selectedOutput")]
    _selected: String,
}

pub(super) fn validate_selection(selection: &V) -> Result<()> {
    decode::<Selection>(selection).map(drop)
}

pub fn select(f: &V, prefer: bool) -> Option<&'static str> {
    choose(prefer, |kind| f["Output"][kind].is_object())
}

fn choose(prefer: bool, has: impl Fn(&str) -> bool) -> Option<&'static str> {
    if has("Oscillate") && (has("Position") || has("HwPositionWithDuration")) {
        return Some(if !prefer {
            "Oscillate"
        } else if has("HwPositionWithDuration") {
            "HwPositionWithDuration"
        } else {
            "Position"
        });
    }
    [
        "Vibrate",
        "Oscillate",
        "Constrict",
        "Rotate",
        "HwPositionWithDuration",
        "Position",
    ]
    .into_iter()
    .find(|k| has(k))
}
pub fn linear(kind: &str) -> bool {
    matches!(kind, "Position" | "HwPositionWithDuration")
}

#[derive(Default)]
struct Motion {
    velocity: f64,
    last_active: Option<Instant>,
}
impl Motion {
    fn plan(
        &mut self,
        input: f64,
        current: f64,
        elapsed_ms: f64,
        now: Instant,
        settings: LinearSettings,
        direct: bool,
    ) -> (f64, u32) {
        let mut speed = settings.max_velocity;
        let mut accel = settings.max_acceleration;
        let dt = elapsed_ms / 1000.;
        let mut target =
            settings.min_position + (1. - input) * (settings.max_position - settings.min_position);
        if input > 0. {
            self.last_active = Some(now);
        } else if self.last_active.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f64() > settings.rest_time
        }) {
            target = settings.rest_position;
            accel = 999.;
            speed = speed.clamp(0., 1.);
        }
        target = target.clamp(0., 1.);
        if direct {
            self.velocity = 0.;
            return (target, 0);
        }
        let duration = (elapsed_ms * settings.duration_multiplier).round() as u32;
        if dt <= 0. {
            return (current, duration);
        }
        let stop = current + self.velocity.signum() * self.velocity.powi(2) / (2. * accel);
        // Historical profiles allow either sign. The limit bounds speed
        // in both directions, regardless of the order of the two bounds.
        let magnitude = speed.abs();
        let limit = |v: f64| v.clamp(-magnitude, magnitude);
        let up = limit(self.velocity + accel * dt);
        let down = limit(self.velocity - accel * dt);
        let a = current + up * dt;
        let b = current + down * dt;
        self.velocity = if target == a {
            up
        } else if target == b {
            down
        } else if (a < target) != (b < target) {
            (target - current) / dt
        } else if target > stop {
            up
        } else {
            down
        };
        let position = current + self.velocity * dt;
        if !(0. ..=1.).contains(&position) {
            self.velocity = 0.
        }
        (position.clamp(0., 1.), duration)
    }
}

// Commands outlive a DeviceList refresh on the same connection. Only an
// output tick changes the applied mode. Discovery can change the selection
// shown in the UI without having sent anything to the device yet.
#[derive(Clone, Copy, Default)]
struct CommandState {
    mode: Option<&'static str>,
    // A mode switch requires a first position write, even at zero.
    position: Option<f64>,
}

#[derive(Default)]
pub struct Controller {
    pub id: String,
    pub selection: Arc<V>,
    device_index: u32,
    feature_index: u32,
    selected: &'static str,
    capabilities: HashMap<String, Object<Capability>>,
    pub level: f64,
    pub links: Vec<f64>,
    commanded: CommandState,
    last_update: Option<Instant>,
    motion: Motion,
    router: Router,
}

pub fn devices(raw: &V, config: &Settings) -> Result<Vec<Controller>> {
    let mut result = vec![];
    for d in raw.as_object().context("Expected Devices map")?.values() {
        let device: Device = decode(d)?;
        for (key, Object(feature)) in device.device_features {
            let Some(capabilities) = feature.output else {
                continue;
            };
            let id = format!("intiface.{}.{}", device.device_index, feature.feature_index);
            let prefer = config.outputs.intiface.get(&id).prefer_linear;
            if let Some(kind) = choose(prefer, |k| capabilities.contains_key(k)) {
                let raw_feature = &d["DeviceFeatures"][&key];
                result.push(Controller {
                    id,
                    device_index: device.device_index,
                    feature_index: feature.feature_index,
                    selected: kind,
                    capabilities,
                    selection: json!({"device":d,"feature":raw_feature,"selectedOutput":kind})
                        .into(),
                    ..Default::default()
                });
            }
        }
    }
    result.sort_by_key(|c| (c.device_index, c.feature_index));
    Ok(result)
}

impl Controller {
    pub(super) fn resume_commands(&mut self, previous: &Self) {
        // Indices can be reused on the same connection. Match all device
        // metadata and this feature, independent of changes to its siblings
        // or our own selectedOutput preference.
        let (Some(device), Some(old)) = (
            self.selection["device"].as_object(),
            previous.selection["device"].as_object(),
        ) else {
            return;
        };
        if self.selection["feature"] == previous.selection["feature"]
            && device.len() == old.len()
            && device
                .iter()
                .all(|(key, value)| key == "DeviceFeatures" || old.get(key) == Some(value))
        {
            self.commanded = previous.commanded;
        }
    }

    pub fn update(&mut self, config: &Settings, inputs: &Inputs, now: Instant) -> Vec<V> {
        let mut commands = vec![];
        let o = config.outputs.intiface.get(&self.id);
        let kind = choose(o.prefer_linear, |k| self.capabilities.contains_key(k)).unwrap();
        if kind != self.selected {
            self.selected = kind;
            Arc::make_mut(&mut self.selection)["selectedOutput"] = json!(kind);
        }
        if self.commanded.mode != Some(kind) {
            commands.extend(self.stop());
            // A newly connected linear feature starts at rest. Changing modes
            // on a live feature instead leaves its first write outstanding.
            self.commanded.position = (self.commanded.mode.is_none() && linear(kind)).then_some(0.);
            self.commanded.mode = Some(kind);
            self.router.reset();
            self.motion.velocity = 0.;
        }
        // The first tick and long pauses use the same bounded motion step.
        const MAX_STEP: Duration = Duration::from_millis(250);
        let elapsed = self.last_update.replace(now).map_or(MAX_STEP, |last| {
            now.saturating_duration_since(last).min(MAX_STEP)
        });
        if !o.enabled {
            self.links = vec![0.; o.route.len()];
            self.router.reset();
            self.motion = Motion {
                velocity: 0.,
                last_active: Some(now),
            };
            self.level = 0.;
            if !linear(kind) {
                commands.push(self.command(kind, 0., 0))
            }
            return commands;
        }
        let elapsed_ms = elapsed.as_secs_f64() * 1000.;
        let (value, reverse) =
            self.router
                .route(&o.route, inputs, elapsed_ms, linear(kind), &mut self.links);
        if linear(kind) {
            let (position, duration) = self.motion.plan(
                value,
                self.commanded.position.unwrap_or_default(),
                elapsed_ms,
                now,
                o.linear,
                kind == "Position",
            );
            if self.commanded.position != Some(position) {
                commands.push(self.command(kind, position, duration));
                self.commanded.position = Some(position);
            }
            self.level = position;
        } else {
            self.level = if kind == "Rotate" && reverse {
                -value
            } else {
                value
            };
            commands.push(self.command(kind, self.level, 0));
        }
        commands
    }

    pub fn stop(&self) -> Option<V> {
        let kind = self.commanded.mode?;
        (!linear(kind)).then(|| self.command(kind, 0., 0))
    }

    fn command(&self, kind: &str, level: f64, duration: u32) -> V {
        let [min, max] = self.capabilities[kind].0.value.map(f64::from);
        let signed = kind == "Rotate" && min < 0.;
        let t = if signed {
            (level + 1.) / 2.
        } else {
            level.abs()
        }
        .clamp(0., 1.);
        let mut mapped = (min + (max - min) * t + 0.5).floor();
        if signed {
            if level > 0.001 && mapped <= 0. && max > 0. {
                mapped = 1.
            }
            if level < -0.001 && mapped >= 0. {
                mapped = -1.
            }
        } else if t > 0.001 && mapped <= min && max > min {
            mapped = min + 1.
        }
        let mut args = json!({"Value":mapped as i32});
        if kind == "HwPositionWithDuration" {
            args["Duration"] = json!(duration)
        }
        json!({
            "DeviceIndex":self.device_index,
            "FeatureIndex":self.feature_index,
            "Command":{(kind):args}
        })
    }
}
