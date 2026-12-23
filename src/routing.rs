//! Shared link modifiers and per-output sampling. Unsupported and disabled
//! links retain their slots so the editor always receives aligned meters.
use crate::{
    config::{self, Object},
    plugins::links::LinkKind,
    runtime::Inputs,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value as V;
use std::collections::{HashMap, HashSet};

/// A link is compiled when settings change. Only its sampler runs on each tick.
pub type Source = Box<dyn Fn(&Inputs, bool) -> Vec<Sample> + Send + Sync>;

#[derive(Clone, Copy)]
pub struct Modifier {
    pub kind: &'static str,
    pub field: &'static str,
    pub default: f64,
    pub max_percent: f32,
}

impl Modifier {
    pub const SCALE: Self = Self {
        kind: "scale",
        field: "scale",
        default: 1.,
        max_percent: 1000.,
    };
    pub const DEAD_ZONE: Self = Self {
        kind: "deadZone",
        field: "level",
        default: 0.,
        max_percent: 100.,
    };
}

pub struct Sample {
    pub name: String,
    pub value: f64,
    pub differentiate: bool,
}

impl Sample {
    pub fn level(name: &str, value: f64) -> Self {
        Self {
            name: name.to_owned(),
            value,
            differentiate: false,
        }
    }
}

#[derive(Default)]
pub struct Route {
    links: Vec<Link>,
    inputs: HashSet<&'static str>,
}

impl Route {
    pub fn parse(links: &[Object<config::Link>], raw: &V) -> Result<Self> {
        let mut route = Self::default();
        for (index, Object(link)) in links.iter().enumerate() {
            let kind = LinkKind::find(&link.plugin, &link.kind);
            let compiled = Link::compile(link, kind, &raw[index])
                .with_context(|| format!("links[{index}] ({})", link.kind))?;
            if let Some(kind) = kind.filter(|_| link.enabled) {
                route.inputs.insert(kind.input.id());
            }
            route.links.push(compiled);
        }
        Ok(route)
    }

    #[cfg(test)]
    pub fn try_new(raw: &V) -> Result<Self> {
        Self::parse(&Vec::deserialize(raw)?, raw)
    }

    #[cfg(test)]
    pub fn new(raw: &V) -> Self {
        Self::try_new(raw).unwrap()
    }

    pub fn len(&self) -> usize {
        self.links.len()
    }

    pub fn uses(&self, plugin: &str) -> bool {
        self.inputs.contains(plugin)
    }
}

struct Link {
    source: Option<Source>,
    dead_zone: f64,
    scale: f64,
}

#[derive(Deserialize)]
struct Modifiers {
    mutators: Vec<Object<Adjustment>>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Adjustment {
    Scale { scale: f64 },
    DeadZone { level: f64 },
}

impl Link {
    fn compile(link: &config::Link, kind: Option<&LinkKind>, raw: &V) -> Result<Self> {
        let mut compiled = Self {
            source: None,
            dead_zone: Modifier::DEAD_ZONE.default,
            scale: Modifier::SCALE.default,
        };
        let Some(kind) = kind else {
            return Ok(compiled);
        };
        if !kind.modifiers.is_empty() {
            let values: Modifiers = config::decode(raw)?;
            // The first occurrence of each modifier wins.
            for Object(adjustment) in values.mutators.into_iter().rev() {
                let spec = match adjustment {
                    Adjustment::Scale { scale } => {
                        compiled.scale = scale;
                        Modifier::SCALE
                    }
                    Adjustment::DeadZone { level } => {
                        compiled.dead_zone = level;
                        Modifier::DEAD_ZONE
                    }
                };
                ensure!(
                    kind.modifiers.iter().any(|m| m.kind == spec.kind),
                    "Unsupported modifier {}",
                    spec.kind
                );
            }
        }
        // Disabled links must still pass validation before they can be saved.
        let source = kind.input.compile(kind.id, raw)?;
        compiled.source = link.enabled.then_some(source);
        Ok(compiled)
    }
}

#[derive(Default)]
pub struct Router {
    previous: HashMap<(usize, String), f64>,
}

impl Router {
    pub fn reset(&mut self) {
        self.previous.clear();
    }

    pub fn route(
        &mut self,
        route: &Route,
        inputs: &Inputs,
        dt: f64,
        linear: bool,
        levels: &mut Vec<f64>,
    ) -> (f64, bool) {
        let mut next = HashMap::new();
        let mut best = 0.;
        let mut backward = false;
        levels.clear();
        for (i, l) in route.links.iter().enumerate() {
            let dead = l.dead_zone;
            let mut peak: f64 = 0.;
            let Some(sample_link) = &l.source else {
                levels.push(0.);
                continue;
            };
            for sample in sample_link(inputs, linear) {
                let key = (i, sample.name);
                let mut v = sample.value;
                let mut reverse = false;
                if sample.differentiate {
                    let diff = v - self.previous.get(&key).copied().unwrap_or(v);
                    reverse = diff < 0.;
                    v = if dt > 0. { diff.abs() * 200. / dt } else { 0. };
                }
                next.insert(key, sample.value);
                if dead >= 1. {
                    v = 0.
                } else if dead > 0. {
                    v = (v - dead) / (1. - dead)
                }
                v *= l.scale;
                peak = peak.max(v);
                if v > best {
                    best = v;
                    backward = reverse
                }
            }
            levels.push(peak);
        }
        self.previous = next;
        (best.min(1.), backward)
    }
}

#[cfg(test)]
mod tests;
