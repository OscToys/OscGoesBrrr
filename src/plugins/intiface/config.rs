use crate::config::{decode, list, parse_address, text};
use anyhow::Result;
use serde::Deserialize;
use serde_json::{Value as V, json};

#[derive(Clone, Copy)]
pub struct LinearField(pub &'static str, pub f64);

impl LinearField {
    pub const VELOCITY: Self = Self("maxv", 3.);
    pub const ACCELERATION: Self = Self("maxa", 20.);
    pub const DURATION: Self = Self("durationMult", 1.);
    pub const MIN: Self = Self("min", 0.);
    pub const MAX: Self = Self("max", 1.);
    pub const REST_POSITION: Self = Self("restingPos", 0.);
    pub const REST_TIME: Self = Self("restingTime", 3.);
}

pub fn migrate(raw: &mut V, settings: &mut V, version: u64) {
    if raw.get("intifaceAddress").is_some() {
        settings["intifaceAddress"] = raw["intifaceAddress"].take();
    }
    settings["useIntifaceMdns"] = if version < 4 {
        json!(false)
    } else {
        raw["useIntifaceMdns"].take()
    };
    // Before version 5 every saved output belonged to Intiface.
    if let Some(outputs) = raw["outputs"].as_array_mut() {
        outputs.retain_mut(|output| {
            if text(&output["id"]).starts_with("intiface.imported.") {
                return false;
            }
            if output.is_object() {
                output["plugin"] = json!("intiface");
            }
            true
        });
    }
}

fn address(value: &str) -> Option<String> {
    let u = parse_address(value)?;
    let host = u.host_str()?;
    let scheme = if u.scheme() == "wss" { "wss" } else { "ws" };
    let port = u.port().unwrap_or(12345);
    Some(format!("{scheme}://{host}:{port}"))
}

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub use_intiface_mdns: bool,
    #[serde(default)]
    pub intiface_address: String,
}

pub(super) fn configure(settings: &mut V) -> Result<Connection> {
    let mut connection: Connection = decode(settings)?;
    match address(&connection.intiface_address) {
        Some(a) if a != "ws://localhost:12345" => {
            settings["intifaceAddress"] = json!(a);
            connection.intiface_address = a;
        }
        _ => {
            settings.as_object_mut().unwrap().remove("intifaceAddress");
            connection.intiface_address.clear();
        }
    }
    Ok(connection)
}

pub fn output<'a>(config: &'a V, id: &str) -> Option<&'a V> {
    list(&config["outputs"])
        .iter()
        .find(|o| o["plugin"] == "intiface" && o["id"] == id)
}

pub fn new_output(id: &str) -> V {
    let links: Vec<_> = crate::plugins::links::LinkKind::all()
        .filter(|kind| kind.default)
        .map(|kind| kind.create())
        .collect();
    json!({"plugin":"intiface","id":id,"links":links})
}
