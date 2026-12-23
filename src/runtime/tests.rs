use super::*;
use crate::{
    plugins::{
        intiface::{Intiface, devices::devices},
        links::new_link,
    },
    tests::{configured, fixture},
};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn idle_ticks_do_not_invalidate_pages_or_copy_device_metadata() {
    use SnapshotRequest::{Home, Logs};
    let mut state = Runtime {
        config: Arc::new(Settings::new(&configured(new_link("constant")))),
        ..Default::default()
    };
    let list = fixture(json!({"Vibrate":{"Value":[0,100]}}));
    let devices = devices(&list, &state.config).unwrap();
    Intiface::replace_devices(&mut state, "test", devices);
    Intiface::tick(&mut state);
    assert_eq!(state.max_level(), 0.1);
    let home = state.snapshot(Home);
    let logs = state.snapshot(Logs);
    assert!(Arc::ptr_eq(
        &home.views.intiface.outputs["intiface.0.0"].selection,
        &state.outputs.intiface.devices[0].selection
    ));
    assert!(logs.views.intiface.outputs.is_empty() && home.logs.is_empty());
    for _ in 0..30 {
        assert!(!Intiface::tick(&mut state).is_empty());
        assert!(!state.changed(Home, &home));
        assert!(!state.changed(Logs, &logs));
    }
    state.outputs.intiface.devices[0].links[0] = 0.99;
    assert!(state.changed(Home, &home));
    assert!(!state.changed(Logs, &logs));
    let home = state.snapshot(Home);
    state.log("new message");
    assert!(state.changed(Logs, &logs));
    assert!(!state.changed(Home, &home));
    state.outputs.intiface.off_subnet = true;
    assert!(state.changed(Home, &home));
    let home = state.snapshot(Home);
    state.outputs.intiface.off_subnet = false;
    assert!(state.changed(Home, &home));
}

#[test]
fn unchanged_home_polls_with_many_parameters_and_outputs() {
    use crate::runtime::SnapshotRequest::Home;
    let state = Shared::default();
    let mut s = state.lock().unwrap();
    s.inputs.osc.received_packet();
    s.inputs.osc.bulk = true;
    for i in 0..1500 {
        s.inputs.osc.avatar.set(&format!("Param{i}"), json!(i));
    }
    let mut list = json!({});
    for i in 0..32 {
        list[i.to_string()] = json!({
            "DeviceIndex": i,
            "DeviceName": "Mock",
            "DeviceFeatures":{"0":{"FeatureIndex":0,"FeatureDescription":"Mock","Output":{"Vibrate":{}}}}
        });
    }
    let controllers = devices(&list, &s.config).unwrap();
    Intiface::replace_devices(&mut s, "test", controllers);
    let snapshot = s.snapshot(Home);
    assert_eq!(snapshot.views.intiface.outputs.len(), 32);
    drop(s);
    let mut held = Duration::ZERO;
    for _ in 0..100 {
        let mut s = state.lock().unwrap();
        let start = Instant::now();
        let seen = std::mem::take(&mut s.seen);
        assert!(!s.changed(Home, &snapshot));
        held += start.elapsed();
        drop(s);
        drop(seen);
    }
    println!("100 unchanged Home checks under lock {held:?}");
}
