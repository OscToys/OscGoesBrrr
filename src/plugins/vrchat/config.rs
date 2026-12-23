use crate::{
    config::{decode, parse_address},
    plugins::links::LinkKind,
    routing::Modifier,
};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value as V, json};

pub const PLUG: &str = "vrchat.sps.plug";
pub const SOCKET: &str = "vrchat.sps.socket";
pub const TOUCH: &str = "vrchat.sps.touch";
pub const PARAM: &str = "vrchat.avatarParameter";

const fn kind(id: &'static str, label: &'static str, default: bool) -> LinkKind {
    LinkKind {
        input: &super::Vrchat,
        id,
        label,
        modifiers: &[Modifier::SCALE, Modifier::DEAD_ZONE],
        default,
    }
}

pub(super) const LINKS: [LinkKind; 4] = [
    kind(PLUG, "spsPlugs", true),
    kind(SOCKET, "spsSockets", true),
    kind(TOUCH, "spsTouch", true),
    kind(PARAM, "avatarParam", false),
];

pub fn migrate(raw: &mut V, settings: &mut V, version: u64) {
    settings["oscProxy"] = raw["oscProxy"].take();
    if version >= 3 {
        settings["useOscQuery"] = raw["useOscQuery"].take();
    }
    for key in ["maxLevelParam", "vrcConfigDir"] {
        if raw.get(key).is_some() {
            settings[key] = raw[key].take();
        }
    }
}

fn proxy_address(value: &str) -> Option<String> {
    let u = parse_address(value)?;
    let host = u.host_str()?;
    let port = u.port()?;
    if host == "localhost" && matches!(port, 9000 | 9001) {
        return None;
    }
    Some(format!("{host}:{port}"))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub use_osc_query: bool,
    pub osc_proxy: Vec<String>,
    #[serde(default)]
    pub max_level_param: String,
    #[serde(default)]
    pub vrc_config_dir: String,
}

pub(super) fn configure(settings: &mut V, loading: bool) -> Result<Connection> {
    let mut connection: Connection = decode(settings)?;
    for target in &mut connection.osc_proxy {
        *target = proxy_address(target).unwrap_or_default();
    }
    if loading {
        connection.osc_proxy.retain(|t| !t.is_empty());
    }
    settings["oscProxy"] = json!(connection.osc_proxy);
    Ok(connection)
}

fn interaction(own: bool, others: bool, movement: bool) -> V {
    let mode = if !own && !others {
        "off"
    } else if movement {
        "movement"
    } else {
        "proximity"
    };
    json!({"mode":mode,"self":own,"others":others||!own})
}

pub fn init_link(link: &mut V, kind: &str) {
    if kind == PARAM {
        link["parameter"] = json!("");
        return;
    }
    link["hands"] = interaction(false, true, true);
    link["filter"] = json!({"include":[],"exclude":[]});
    if kind != TOUCH {
        link["plugs"] = interaction(false, true, kind == PLUG);
        link["sockets"] = interaction(false, true, kind == SOCKET);
    }
}

pub fn migrate_link(kind: &str, link: &mut V, version: u64) -> Result<()> {
    let modifiers = link["mutators"]
        .as_array_mut()
        .context("Invalid legacy modifiers")?;
    let movement = modifiers.iter().any(|m| m["kind"] == "motionBased");
    modifiers.retain(|m| m["kind"] != "motionBased");
    if kind == PARAM {
        return Ok(());
    }
    let socket = kind == SOCKET;
    let old = version == 1;
    let mut take = |key: &str| -> Result<bool> {
        link.as_object_mut()
            .unwrap()
            .remove(key)
            .and_then(|v| v.as_bool())
            .with_context(|| format!("Invalid legacy interaction {key}"))
    };
    let hands = if old && kind == TOUCH {
        interaction(false, true, true)
    } else if old {
        interaction(take("touchSelf")?, take("touchOthers")?, true)
    } else {
        interaction(take("ownHands")?, take("otherHands")?, true)
    };
    if kind != TOUCH {
        let (own, others, frot) = if old {
            ("penSelf", "penOthers", "frotOthers")
        } else if socket {
            ("myPlugs", "otherPlugs", "otherSockets")
        } else {
            ("mySockets", "otherSockets", "otherPlugs")
        };
        let depth = interaction(take(own)?, take(others)?, movement);
        let rubbing = interaction(false, take(frot)?, true);
        link[if socket { "plugs" } else { "sockets" }] = depth;
        link[if socket { "sockets" } else { "plugs" }] = rubbing;
    }
    link["hands"] = hands;
    if old {
        for k in [
            "touchSelf",
            "touchOthers",
            "penSelf",
            "penOthers",
            "frotOthers",
        ] {
            link.as_object_mut().unwrap().remove(k);
        }
    }
    Ok(())
}
