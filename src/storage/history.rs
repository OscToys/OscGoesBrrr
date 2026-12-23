//! Device history has shared timestamps and one selection per output plugin.
use crate::{
    config::{Object, decode},
    plugins,
    runtime::Seen,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value as V, json};
use std::collections::HashMap;
use std::sync::Arc;

pub fn defaults() -> V {
    json!({"version":1,"deviceHistory":{}})
}

pub fn record(h: &mut V, seen: Vec<Seen>) {
    for Seen {
        plugin,
        id,
        selection,
        time,
    } in seen
    {
        let item = &mut h["deviceHistory"][&id];
        let first = item.get("firstSeen").cloned().unwrap_or(json!(time));
        item["firstSeen"] = first;
        item["lastSeen"] = json!(time);
        item[plugin] = Arc::unwrap_or_clone(selection);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct History {
    version: u64,
    device_history: HashMap<String, Object<Timestamps>>,
}

#[derive(Deserialize)]
struct Timestamps {
    #[serde(rename = "firstSeen")]
    _first_seen: f64,
    #[serde(rename = "lastSeen")]
    _last_seen: f64,
}

pub fn validate(v: &V) -> Result<()> {
    let history: History = decode(v)?;
    ensure!(history.version == 1, "Unsupported device history version");
    for id in history.device_history.keys() {
        let item = &v["deviceHistory"][id];
        for output in plugins::outputs() {
            if let Some(selection) = item.get(output.id()) {
                output
                    .validate_selection(selection)
                    .with_context(|| format!("deviceHistory.{id}.{}", output.id()))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_checks_nested_device_ids_and_capability_ranges() {
        let device = crate::tests::fixture(json!({"Vibrate":{"Value":[0,100]}}));
        let mut doc = defaults();
        doc["deviceHistory"]["intiface.0.0"] = json!({
            "firstSeen":1,
            "lastSeen":2,
            "intiface":{
                "device":device["0"],
                "feature":device["0"]["DeviceFeatures"]["0"],
                "selectedOutput":"Vibrate"
            }
        });
        validate(&doc).unwrap();
        for (path, bad) in [
            ("/firstSeen", V::Null),
            ("/intiface/device/DeviceIndex", json!(-1)),
            (
                "/intiface/device/DeviceFeatures/0/FeatureIndex",
                json!(4294967296_u64),
            ),
            ("/intiface/feature/Output/Vibrate/Value", json!([0, 1, 2])),
            (
                "/intiface/feature/Output/Vibrate/Value",
                json!([0, 2147483648_u64]),
            ),
            ("/intiface/feature/Output/Vibrate", json!({"Duration":null})),
            ("/intiface/selectedOutput", json!(false)),
        ] {
            let mut invalid = doc.clone();
            *invalid["deviceHistory"]["intiface.0.0"]
                .pointer_mut(path)
                .unwrap() = bad;
            assert!(validate(&invalid).is_err(), "{path}");
        }
    }

    #[test]
    fn preserve_history_from_unavailable_plugins() {
        let mut data = defaults();
        let original = json!({"firstSeen": 1, "lastSeen": 2, "private": {"custom":true}});
        data["deviceHistory"]["example"] = original.clone();
        record(
            &mut data,
            vec![Seen {
                plugin: "another",
                id: "example".into(),
                time: 5,
                selection: json!({"index":7}).into(),
            }],
        );
        validate(&data).unwrap();
        let item = &data["deviceHistory"]["example"];
        assert_eq!(item["firstSeen"], 1);
        assert_eq!(item["lastSeen"], 5);
        assert_eq!(item["private"], original["private"]);
        assert_eq!(item["another"]["index"], 7);
    }
}
