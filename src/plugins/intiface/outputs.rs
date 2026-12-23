use super::config::LinearField;
use crate::{
    config::{self, Object},
    routing::Route,
};
use anyhow::Result;
use serde::Deserialize;
use serde_json::Value as V;
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub struct Outputs {
    outputs: HashMap<String, Output>,
    unlinked: Output,
}

pub struct Output {
    pub enabled: bool,
    pub prefer_linear: bool,
    pub linear: LinearSettings,
    pub route: Arc<Route>,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            enabled: true,
            prefer_linear: false,
            linear: LinearSettings::default(),
            route: Arc::default(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutputSettings {
    #[serde(default)]
    prefer_linear: bool,
    #[serde(default, rename = "updatesPerSecond")]
    _updates_per_second: f64,
    #[serde(default)]
    linear: Object<LinearSettings>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct LinearSettings {
    #[serde(rename = "maxv")]
    pub max_velocity: f64,
    #[serde(rename = "maxa")]
    pub max_acceleration: f64,
    #[serde(rename = "durationMult")]
    pub duration_multiplier: f64,
    #[serde(rename = "min")]
    pub min_position: f64,
    #[serde(rename = "max")]
    pub max_position: f64,
    #[serde(rename = "restingPos")]
    pub rest_position: f64,
    #[serde(rename = "restingTime")]
    pub rest_time: f64,
}

impl Default for LinearSettings {
    fn default() -> Self {
        Self {
            max_velocity: LinearField::VELOCITY.1,
            max_acceleration: LinearField::ACCELERATION.1,
            duration_multiplier: LinearField::DURATION.1,
            min_position: LinearField::MIN.1,
            max_position: LinearField::MAX.1,
            rest_position: LinearField::REST_POSITION.1,
            rest_time: LinearField::REST_TIME.1,
        }
    }
}

impl Outputs {
    pub(super) fn insert(
        &mut self,
        output: &config::Output,
        raw: &mut V,
        reuse_routes: Option<&Self>,
    ) -> Result<()> {
        let settings: OutputSettings = config::decode(raw)?;
        if raw["linear"]
            .as_object()
            .is_some_and(|fields| fields.is_empty())
        {
            raw.as_object_mut().unwrap().remove("linear");
        }
        let route = match reuse_routes.and_then(|old| old.outputs.get(&output.id)) {
            Some(old) => old.route.clone(),
            None => Arc::new(Route::parse(&output.links, &raw["links"])?),
        };
        // Validate duplicates as well, but the first output with a given ID wins.
        self.outputs.entry(output.id.clone()).or_insert(Output {
            enabled: output.enabled,
            prefer_linear: settings.prefer_linear,
            linear: settings.linear.0,
            route,
        });
        Ok(())
    }

    pub fn get(&self, id: &str) -> &Output {
        self.outputs.get(id).unwrap_or(&self.unlinked)
    }
}
