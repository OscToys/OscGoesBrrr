//! Parsing produces both the lossless editor document and the typed runtime
//! settings. A failed edit never replaces either snapshot.
use crate::{
    config::{self, Config, Object, list, text},
    plugins::{self, CompiledOutputs, PluginSettings},
    routing::Route,
};
use anyhow::{Context, Result, ensure};
use serde_json::Value as V;
use std::{collections::HashMap, sync::Arc};

pub struct Settings {
    pub document: Arc<V>,
    pub release_channel: config::ReleaseChannel,
    pub plugins: PluginSettings,
    pub outputs: Arc<CompiledOutputs>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::parse(config::defaults(), true, None).expect("valid built-in settings")
    }
}

impl Settings {
    pub fn parse(mut document: V, loading: bool, previous: Option<&Self>) -> Result<Self> {
        let cfg: Config = config::decode(&document)?;
        ensure!(
            cfg.version == 5,
            "Unsupported config version {}",
            cfg.version
        );
        let mut plugins = PluginSettings::default();
        for plugin in plugins::ALL {
            let name = plugin.id();
            ensure!(
                cfg.plugins
                    .get(name)
                    .is_some_and(|section| section.0.version.get() == plugin.version()),
                "Missing or unsupported plugin {name}"
            );
            plugin
                .configure(&mut document["plugins"][name], loading, &mut plugins)
                .with_context(|| format!("plugins.{name}"))?;
        }
        let outputs = match previous {
            Some(old) if old.document["outputs"] == document["outputs"] => old.outputs.clone(),
            _ => Arc::new(compile(&cfg, &mut document, previous)?),
        };
        Ok(Self {
            document: Arc::new(document),
            release_channel: cfg.release_channel,
            plugins,
            outputs,
        })
    }

    #[cfg(test)]
    pub fn new(config: &V) -> Self {
        Self::parse(config.clone(), false, None).unwrap()
    }
}

fn compile(cfg: &Config, document: &mut V, previous: Option<&Settings>) -> Result<CompiledOutputs> {
    // Match by owner and device ID, since deletions can shift every later index.
    let mut prior = HashMap::new();
    if let Some(old) = previous {
        for output in list(&old.document["outputs"]) {
            let key = (text(&output["plugin"]), text(&output["id"]));
            prior.entry(key).or_insert(&output["links"]);
        }
    }

    let mut compiled = CompiledOutputs::default();
    for (index, Object(output)) in cfg.outputs.iter().enumerate() {
        let raw = &mut document["outputs"][index];
        let key = (output.plugin.as_str(), output.id.as_str());
        let reuse = previous
            .filter(|_| prior.get(&key).copied() == Some(&raw["links"]))
            .map(|old| old.outputs.as_ref());
        let result = match plugins::find(&output.plugin).and_then(|p| p.output()) {
            Some(plugin) => plugin.compile_output(output, raw, reuse, &mut compiled),
            // Known links on an unavailable output still have to be valid.
            None => Route::parse(&output.links, &raw["links"]).map(drop),
        };
        result.with_context(|| format!("outputs[{index}] ({})", output.id))?;
    }
    Ok(compiled)
}
