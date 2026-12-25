use super::{
    OscSession,
    config::{PARAM, PLUG, SOCKET, TOUCH},
    contacts::{Contacts, Mode},
};
use crate::{config::decode, routing::Sample};
use serde::Deserialize;
use serde_json::Value as V;
use std::collections::{BTreeMap, HashMap};

pub enum Source {
    Parameter(String),
    Contacts(Box<Contacts>),
}

#[derive(Deserialize)]
struct ParameterLink<'a> {
    parameter: &'a str,
}

impl Source {
    pub fn new(kind: &'static str, link: &V) -> anyhow::Result<Self> {
        if kind == PARAM {
            let ParameterLink { parameter } = decode(link)?;
            Ok(Self::Parameter(parameter.trim().to_owned()))
        } else {
            Ok(Self::Contacts(Box::new(Contacts::new(kind, link)?)))
        }
    }
}

#[derive(Default)]
pub struct Avatar {
    pub params: BTreeMap<String, V>,
    pub revision: u64,
    pub has_supported_version: bool,
    zones: Vec<Zone>,
}
#[derive(Default)]
struct Zone {
    family: &'static str,
    id: String,
    tps: bool,
    advanced: bool,
    // Full OSC prefix including the protocol, family, zone ID and trailing slash.
    path: String,
    values: HashMap<String, V>,
    lengths: [Detector; 2],
}
#[derive(Default)]
struct Detector {
    legacy: Option<f64>,
    samples: Vec<f64>,
    fallback: f64,
}

impl Detector {
    fn observe(&mut self, root: f64, tip: f64) {
        if root < 0.01 || tip < 0.01 {
            self.fallback = 0.;
            self.samples.clear();
        } else if root <= 0.95 && tip - root >= 0.02 {
            if tip > 0.99 {
                self.fallback = self.fallback.max(tip - root)
            } else {
                self.samples.insert(0, tip - root);
                self.samples.truncate(8);
            }
        }
    }

    // Root and tip arrive independently. Use the closest pair of recent lengths.
    fn length(&self) -> f64 {
        if self.samples.len() < 4 {
            return self.fallback;
        }
        let mut sorted = self.samples.clone();
        sorted.sort_by(f64::total_cmp);
        sorted
            .windows(2)
            .min_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
            .unwrap()[1]
    }
}

impl Avatar {
    pub fn haptics_disabled(&self) -> bool {
        self.params
            .get("OGB/HapticsDisabled")
            .is_some_and(|v| v == true || v.as_f64() == Some(1.))
    }

    pub fn set(&mut self, name: &str, value: V) {
        if self.params.get(name) != Some(&value) {
            self.revision += 1;
            self.params.insert(name.to_owned(), value.clone());
            self.has_supported_version |=
                matches!(name, "OGB/Version/11" | "VFH/Version/9" | "VFH/Version/10")
                    || name.starts_with("OGB/Pen/") && name.ends_with("/Version/8")
                    || name.starts_with("OGB/Orf/") && name.ends_with("/Version/9");
        }
        // Repeated samples still feed the distance detectors.
        let (rest, tps) = if let Some(p) = name.strip_prefix("OGB/") {
            (p, false)
        } else if let Some(p) = name.strip_prefix("TPS_Internal/") {
            (p, true)
        } else if let Some(p) = name.strip_prefix("VFH/Zone/") {
            (p, false)
        } else {
            return;
        };
        let Some((wire, rest)) = rest.split_once('/') else {
            return;
        };
        let Some((id, key)) = rest.split_once('/') else {
            return;
        };
        if id.is_empty() || key.is_empty() {
            return;
        }
        let (family, advanced) = match wire {
            "Pen" => (PLUG, false),
            "Orf" => (SOCKET, false),
            "Plug" => (PLUG, true),
            "Socket" => (SOCKET, true),
            "Touch" => (TOUCH, false),
            _ => return,
        };
        // Use the same identity for the zone and its movement history.
        let path = &name[..name.len() - key.len()];
        let index = self
            .zones
            .iter()
            .position(|z| z.path == path)
            .unwrap_or_else(|| {
                self.zones.push(Zone {
                    family,
                    id: id.into(),
                    advanced,
                    tps,
                    path: path.to_owned(),
                    ..Default::default()
                });
                self.zones.len() - 1
            });
        let z = &mut self.zones[index];
        z.values.insert(key.to_string(), value);
        z.observe(Some(key));
    }

    // Parameters survive a pause. Inferred lengths belong to a continuous
    // stream of observations and start from one sample of the current values.
    pub(super) fn start_tracking(&mut self) {
        for zone in &mut self.zones {
            zone.lengths = Default::default();
            zone.observe(None);
        }
    }

    pub fn ids(&self) -> Vec<(&str, &str)> {
        self.active().map(|z| (z.family, z.id.as_str())).collect()
    }
    fn active(&self) -> impl Iterator<Item = &Zone> {
        let native = self.zones.iter().any(|z| !z.tps);
        self.zones.iter().filter(move |z| !native || !z.tps)
    }
}

impl OscSession {
    pub(super) fn samples(&self, source: &Source, linear: bool) -> Vec<Sample> {
        let avatar = self.active_avatar();
        match source {
            Source::Parameter(key) if !key.is_empty() => {
                let value = avatar.params.get(key).map_or(0., |v| {
                    v.as_f64().unwrap_or(if v == true { 1. } else { 0. })
                });
                vec![Sample::level(PARAM, value)]
            }
            Source::Contacts(contacts) => {
                let scale = avatar
                    .params
                    .get("EyeHeightAsMeters")
                    .and_then(V::as_f64)
                    .filter(|h| *h > 0.)
                    .map_or(1., |h| 1.5 / h);
                let mut samples = vec![];
                for z in avatar
                    .active()
                    .filter(|z| z.family == contacts.family && contacts.accepts(&z.id))
                {
                    z.collect(contacts, linear, scale, self.generation, &mut samples);
                }
                samples
            }
            _ => Vec::new(),
        }
    }
}
impl Zone {
    fn observe(&mut self, changed: Option<&str>) {
        if self.family != SOCKET || self.tps {
            return;
        }
        for (i, p) in ["Self", "Others"].into_iter().enumerate() {
            if self.advanced {
                if changed
                    .is_none_or(|key| key == "DepthRadius" || key.starts_with(&format!("Depth{p}")))
                {
                    self.lengths[i].legacy = self.length(i, p);
                }
            } else if changed
                .is_none_or(|key| key == format!("Pen{p}NewRoot") || key == format!("Pen{p}NewTip"))
            {
                let (root, tip) = self.root_tip(p);
                self.lengths[i].observe(root, tip);
            }
        }
    }

    fn num(&self, key: &str) -> f64 {
        self.values.get(key).and_then(V::as_f64).unwrap_or_default()
    }
    fn flag(&self, key: &str) -> bool {
        self.values
            .get(key)
            .is_some_and(|v| v == true || self.num(key) != 0.)
    }
    fn root_tip(&self, p: &str) -> (f64, f64) {
        (
            self.num(&format!("Pen{p}NewRoot")),
            self.num(&format!("Pen{p}NewTip")),
        )
    }
    fn length(&self, i: usize, p: &str) -> Option<f64> {
        let prefix = format!("Depth{p}");
        let prox = self.num(&prefix);
        let sep = self
            .values
            .get(&format!("{prefix}_PointSeparation"))?
            .as_f64()?;
        if prox <= 0. || sep < 0. {
            return None;
        }
        if self.family == PLUG {
            return Some(self.num("LengthMult1") * self.num("LengthMult2"));
        }
        let tag = format!("{prefix}_CollisionTag_SPS/Plug/");
        if self
            .values
            .iter()
            .any(|(key, v)| key.starts_with(&tag) && (v == true || self.num(key) > 0.))
        {
            return None;
        }
        let radius = self.num("DepthRadius");
        let cached = self.lengths[i].legacy;
        if (prox >= 1. && cached.is_some()) || radius <= 0. {
            return cached;
        }
        let estimate = sep - radius * (1. - prox);
        (estimate > 0. && estimate <= 3.).then_some(estimate)
    }
    fn depth(&self, i: usize, p: &str) -> f64 {
        if self.tps {
            return self.num(if self.family == SOCKET {
                "Depth_In"
            } else {
                "RootRoot"
            });
        }
        if self.advanced {
            let prefix = format!("Depth{p}");
            let sep = self
                .values
                .get(&format!("{prefix}_PointSeparation"))
                .and_then(V::as_f64)
                .unwrap_or(-1.);
            if self.num(&prefix) <= 0. || sep < 0. {
                return 0.;
            }
            let tag = format!("{prefix}_CollisionTag_SPS/Plug/");
            let length = if self.family == SOCKET
                && self
                    .values
                    .iter()
                    .any(|(k, v)| k.starts_with(&tag) && (v == true || self.num(k) > 0.))
            {
                self.num(&format!("{prefix}_SenderLossyScaleZ"))
            } else {
                self.length(i, p).unwrap_or_default()
            };
            return if length > 0. && length.is_finite() {
                (1. - sep / length).clamp(0., 1.)
            } else {
                0.
            };
        }
        if self.family == SOCKET {
            let (r, t) = self.root_tip(p);
            if (r > 0. || t > 0.)
                && ["Root", "Tip"].iter().all(|k| {
                    self.values
                        .get(&format!("Pen{p}New{k}"))
                        .is_some_and(V::is_number)
                })
            {
                let len = self.lengths[i].length();
                return if len > 0. && t > 0.99 {
                    1. - (1. - r) / len
                } else {
                    0.
                };
            }
            if i == 1 && self.values.contains_key("PenOthersClose") && !self.flag("PenOthersClose")
            {
                return 0.;
            }
        }
        self.num(&format!("Pen{p}"))
    }
    fn collect(
        &self,
        contacts: &Contacts,
        linear: bool,
        scale: f64,
        generation: u64,
        out: &mut Vec<Sample>,
    ) {
        let mut push = |mode: Mode, contact: &str, position: f64, velocity: bool| {
            if mode == Mode::Off {
                return;
            }
            let movement = !linear && mode == Mode::Movement && position > 0.;
            let speed_key = format!("{contact}_SenderVelocityMagnitude");
            let native = movement && velocity && self.values.contains_key(&speed_key);
            out.push(Sample {
                // Two avatars can use the same path without an idle tick between them.
                name: format!("{generation}/{}{mode:?}/{contact}", self.path),
                value: if native {
                    self.num(&speed_key).max(0.) * scale
                } else {
                    position.max(0.)
                },
                differentiate: movement && !native,
            })
        };
        let parties = ["Self", "Others"];
        let socket = self.family == SOCKET;
        if !linear && !self.tps {
            for (i, p) in parties.into_iter().enumerate() {
                if !contacts.hands.accepts(i) {
                    continue;
                }
                let key = if self.family == TOUCH {
                    p.to_string()
                } else {
                    format!("Touch{p}")
                };
                let close =
                    self.advanced || self.family == TOUCH || self.flag(&format!("{key}Close"));
                push(
                    contacts.hands.mode,
                    &key,
                    if close { self.num(&key) } else { 0. },
                    true,
                );
            }
        }
        if self.family == TOUCH {
            return;
        }
        for (i, p) in parties.into_iter().enumerate() {
            if contacts.depth.accepts(i) && (!self.tps || i == 1) {
                push(
                    contacts.depth.mode,
                    &format!("Depth{p}"),
                    self.depth(i, p),
                    self.advanced && !self.tps,
                );
            }
        }
        if !linear && !self.tps {
            let close = socket || self.advanced || self.flag("FrotOthersClose");
            push(
                contacts.frot,
                "FrotOthers",
                if close { self.num("FrotOthers") } else { 0. },
                true,
            );
        }
    }
}
