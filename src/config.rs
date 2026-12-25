//! Deserialize typed settings over the original JSON. Editors and migrations
//! keep the original document so unrecognized plugin fields survive a save.
mod schema;
use crate::plugins::{self, links::LinkKind};
use anyhow::{Context, Result, ensure};
pub use schema::{Object, decode};
use serde::Deserialize;
use serde_json::{Value as V, json};
use std::{collections::HashMap, num::NonZeroU64};

pub fn defaults() -> V {
    let mut config = json!({"version":5,"outputs":[],"plugins":{}});
    for plugin in plugins::ALL {
        config["plugins"][plugin.id()] = plugin.defaults();
    }
    config
}

pub fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn parse_address(value: &str) -> Option<url::Url> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let uri = if v.bytes().all(|b| b.is_ascii_digit()) {
        format!("ws://localhost:{v}")
    } else if v.contains("://") {
        v.to_owned()
    } else {
        format!("ws://{v}")
    };
    let mut url = url::Url::parse(&uri).ok()?;
    match url.host_str()? {
        "127.0.0.1" => url.set_host(Some("localhost")).ok()?,
        host if host.contains('=') => return None,
        _ => (),
    }
    Some(url)
}

pub fn upgrade_config(mut raw: V) -> Result<V> {
    let v = raw["version"]
        .as_u64()
        .context("Missing or invalid config version")?;
    ensure!((1..=5).contains(&v), "Unsupported config version {v}");
    if v == 5 {
        // New built-ins may have no section in an older v5 file. Never
        // overwrite a present section, even if its contents are invalid.
        raw["plugins"]
            .as_object()
            .filter(|sections| !sections.is_empty())
            .context("Missing plugins")?;
        for plugin in plugins::ALL {
            let id = plugin.id();
            if raw["plugins"].get(id).is_none() {
                // A saved route proves the plugin was already in use. Filling
                // in missing settings could activate it under new defaults.
                ensure!(
                    !list(&raw["outputs"]).iter().any(|output| {
                        output["plugin"] == id
                            || list(&output["links"])
                                .iter()
                                .any(|link| link["plugin"] == id)
                    }),
                    "Missing plugins.{id} settings for a configured output or link"
                );
                raw["plugins"][id] = plugin.defaults();
            }
        }
        return Ok(raw);
    }
    let mut c = defaults();
    for plugin in plugins::ALL {
        plugin.migrate(&mut raw, &mut c["plugins"][plugin.id()], v);
    }
    for o in raw["outputs"]
        .as_array_mut()
        .context("Invalid legacy outputs")?
    {
        ensure!(o.is_object(), "Invalid legacy output");
        for l in o["links"].as_array_mut().context("Invalid legacy links")? {
            ensure!(l.is_object(), "Invalid legacy link");
            LinkKind::migrate(l, v)?;
        }
        c["outputs"].as_array_mut().unwrap().push(o.take());
    }
    Ok(c)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u64,
    #[serde(default, rename = "releaseChannel")]
    pub release_channel: ReleaseChannel,
    pub plugins: HashMap<String, Object<PluginVersion>>,
    pub outputs: Vec<Object<Output>>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String")]
pub enum ReleaseChannel {
    #[default]
    Stable,
    Beta,
}

impl TryFrom<String> for ReleaseChannel {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "beta" => Ok(Self::Beta),
            _ => Err("releaseChannel must be \"beta\" or omitted"),
        }
    }
}

#[derive(Deserialize)]
pub struct PluginVersion {
    pub version: NonZeroU64,
}

#[derive(Deserialize)]
pub struct Output {
    pub id: String,
    pub plugin: String,
    #[serde(default = "on")]
    pub enabled: bool,
    pub links: Vec<Object<Link>>,
}

#[derive(Deserialize)]
pub struct Link {
    pub plugin: String,
    pub kind: String,
    #[serde(default = "on")]
    pub enabled: bool,
}

fn on() -> bool {
    true
}
