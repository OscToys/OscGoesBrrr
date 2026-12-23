mod capture;

use super::{
    Plugin,
    links::{InputPlugin, LinkKind},
};
use crate::routing::{Modifier, Sample, Source};
use serde_json::Value as V;
use std::time::{Duration, Instant};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub struct Level {
    pub measured: Instant,
    pub value: f64,
}

impl Level {
    pub fn current(self) -> f64 {
        if self.measured.elapsed() < Duration::from_secs(1) {
            self.value
        } else {
            0.
        }
    }
}

pub struct Audio;

impl Plugin for Audio {
    super::plugin_id!("audio");

    fn register(&self, services: &mut crate::runtime::Services) {
        services.background.push(capture::run);
    }

    fn links(&self) -> &'static [LinkKind] {
        &[LinkKind {
            input: &Audio,
            id: "systemAudio",
            label: "systemAudio",
            modifiers: &[Modifier::SCALE],
            default: false,
        }]
    }
}

impl InputPlugin for Audio {
    fn compile(&self, kind: &'static str, _link: &V) -> anyhow::Result<Source> {
        Ok(Box::new(move |inputs, linear| {
            if linear {
                Vec::new()
            } else {
                vec![Sample::level(kind, inputs.audio.map_or(0., Level::current))]
            }
        }))
    }
}
