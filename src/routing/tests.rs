use crate::{
    plugins::{intiface::devices::devices, links::new_link, vrchat::config::TOUCH},
    runtime::{Inputs, Runtime, Settings},
    tests::{configured, fixture},
};
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[test]
fn routes_preserve_meter_slots_filters_and_unknown_payloads() {
    let mut touch = new_link(TOUCH);
    touch["hands"]["mode"] = json!("proximity");
    touch["filter"] = json!({"include":[" A ", "B"], "exclude":["B"]});
    let mut config = configured(touch);
    let links = config["outputs"][0]["links"].as_array_mut().unwrap();
    links.push(json!({"plugin":"custom","kind":"constant","payload":{"x":42}}));
    links.push(new_link("systemAudio"));
    links[2]["enabled"] = json!(false);
    let original = config.clone();
    let mut state = Runtime {
        config: Arc::new(Settings::new(&config)),
        ..Default::default()
    };
    state.outputs.intiface.devices = devices(
        &fixture(json!({"Vibrate":{"Value":[0,100]}})),
        &state.config,
    )
    .unwrap();
    let mut inputs = Inputs::default();
    inputs.osc.received_packet();
    inputs.osc.bulk = true;
    let start = Instant::now();
    inputs.audio = Some(crate::plugins::audio::Level {
        measured: start,
        value: 0.6,
    });
    for (id, value) in [("A", 0.25), ("B", 0.9), ("C", 1.)] {
        inputs
            .osc
            .avatar
            .set(&format!("OGB/Touch/{id}/Others"), json!(value));
    }
    assert!(!state.uses_input("audio"));
    state.outputs.intiface.devices[0].update(&state.config, &inputs, start);
    assert_eq!(state.outputs.intiface.devices[0].links, [0.25, 0., 0.]);
    assert_eq!(config, original);
    config["outputs"][0]["links"][2]["enabled"] = json!(true);
    state.config = Arc::new(Settings::new(&config));
    assert!(state.uses_input("audio"));
    state.outputs.intiface.devices[0].update(
        &state.config,
        &inputs,
        start + Duration::from_millis(100),
    );
    assert_eq!(state.outputs.intiface.devices[0].links, [0.25, 0., 0.6]);
    config["outputs"][0]["enabled"] = json!(false);
    state.config = Arc::new(Settings::new(&config));
    assert!(!state.uses_input("audio"));
}

#[test]
fn matching_zone_ids_from_different_protocols_do_not_create_motion() {
    use super::{Route, Router};
    let route = Route::new(&json!([new_link(TOUCH)]));
    let mut inputs = Inputs::default();
    inputs.osc.received_packet();
    inputs.osc.bulk = true;
    inputs.osc.avatar.set("OGB/Touch/Zone/Others", json!(0.25));
    inputs
        .osc
        .avatar
        .set("VFH/Zone/Touch/Zone/Others", json!(0.75));
    let mut router = Router::default();
    let mut levels = Vec::new();
    for _ in 0..3 {
        let output = router.route(&route, &inputs, 1000. / 15., false, &mut levels);
        assert_eq!(output, (0., false));
        assert_eq!(levels, [0.]);
    }
    inputs
        .osc
        .avatar
        .set("VFH/Zone/Touch/Zone/Others", json!(0.5));
    assert_eq!(
        router.route(&route, &inputs, 100., false, &mut levels),
        (0.5, true)
    );
}
