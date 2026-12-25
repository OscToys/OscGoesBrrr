//! Shared fixtures for integration tests.
mod compatibility;
pub(crate) mod intiface;

use crate::config::defaults;
use serde_json::{Value as V, json};

pub(crate) fn fixture(caps: V) -> V {
    json!({"0":{
        "DeviceIndex":0,"DeviceName":"Mock",
        "DeviceFeatures":{"0":{"FeatureIndex":0,"FeatureDescription":"Mock feature","Output":caps}}
    }})
}
pub(crate) fn configured(link: V) -> V {
    let mut c = defaults();
    c["outputs"] = json!([{"plugin":"intiface","id":"intiface.0.0","links":[link]}]);
    c
}
