use super::devices::{Controller, devices};
use crate::plugins::OutputPlugin;
use crate::{
    plugins::{links::new_link, vrchat::config::PARAM},
    runtime::{Inputs, Runtime, Settings},
    tests::{configured, fixture},
};
use serde_json::{Value as V, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[test]
fn linear_settings_preserve_named_values_and_defaults() {
    use crate::plugins::intiface::outputs::LinearSettings;
    let mut config = configured(new_link(PARAM));
    config["outputs"][0]["linear"] = json!({
        "restingTime": 4.5,
        "min": 0.2,
        "maxv": 2.5,
        "durationMult": 1.2,
        "restingPos": 0.3,
        "max": 0.85
    });
    let settings = Settings::new(&config);
    assert_eq!(
        settings.outputs.intiface.get("intiface.0.0").linear,
        LinearSettings {
            max_velocity: 2.5,
            max_acceleration: 20.,
            duration_multiplier: 1.2,
            min_position: 0.2,
            max_position: 0.85,
            rest_position: 0.3,
            rest_time: 4.5,
        }
    );
}

#[test]
fn mode_changes_and_disabled_linear() {
    let mut config = configured(new_link("constant"));
    let caps = json!({"Oscillate":{"Value":[0,100]},"Position":{"Value":[0,100]}});
    let mut d = devices(&fixture(caps), &Settings::new(&config))
        .unwrap()
        .remove(0);
    let inputs = Inputs::default();
    let start = Instant::now();
    let cmds = d.update(&Settings::new(&config), &inputs, start);
    assert_eq!(cmds[0]["Command"], json!({"Oscillate":{"Value":10}}));
    config["outputs"][0]["preferLinear"] = json!(true);
    let cmds = d.update(
        &Settings::new(&config),
        &inputs,
        start + Duration::from_millis(100),
    );
    assert_eq!(cmds[0]["Command"], json!({"Oscillate":{"Value":0}}));
    assert_eq!(cmds[1]["Command"], json!({"Position":{"Value":0}}));
    config["outputs"][0]["enabled"] = json!(false);
    assert!(
        d.update(
            &Settings::new(&config),
            &inputs,
            start + Duration::from_millis(200),
        )
        .is_empty()
    );
    assert!(d.stop().is_none());
}

fn depth_controller(caps: V, linear: V) -> (Controller, Settings, Inputs) {
    let mut link = new_link(PARAM);
    link["parameter"] = json!("Depth");
    let mut config = configured(link);
    config["outputs"][0]["linear"] = linear;
    let settings = Settings::new(&config);
    let device = devices(&fixture(caps), &settings).unwrap().remove(0);
    let mut inputs = Inputs::default();
    inputs.osc.received_packet();
    inputs.osc.bulk = true;
    (device, settings, inputs)
}

#[test]
fn motion_uses_elapsed_time_and_caps_the_first_tick_and_long_pauses() {
    let (mut device, settings, mut inputs) = depth_controller(
        json!({"HwPositionWithDuration":{"Value":[0,100]}}),
        json!({}),
    );
    let start = Instant::now();
    inputs.osc.avatar.set("Depth", json!(0.5));
    let first = device.update(&settings, &inputs, start);
    assert_eq!(
        first[0]["Command"]["HwPositionWithDuration"]["Duration"],
        250
    );
    assert_eq!(device.level, 0.5);

    inputs.osc.avatar.set("Depth", json!(0.25));
    assert!(device.update(&settings, &inputs, start).is_empty());
    let next = device.update(&settings, &inputs, start + Duration::from_millis(50));
    assert_eq!(next[0]["Command"]["HwPositionWithDuration"]["Duration"], 50);
    let resumed = device.update(&settings, &inputs, start + Duration::from_secs(2));
    assert_eq!(
        resumed[0]["Command"]["HwPositionWithDuration"]["Duration"],
        250
    );
    assert_eq!(device.level, 0.75);
}

#[test]
fn rest_uses_the_full_time_since_last_activity() {
    let (mut device, settings, mut inputs) = depth_controller(
        json!({"Position":{"Value":[0,100]}}),
        json!({"restingTime":1.5,"restingPos":0.25}),
    );
    let start = Instant::now();
    device.update(&settings, &inputs, start);
    assert_eq!(device.level, 0.25);
    inputs.osc.avatar.set("Depth", json!(0.5));
    let active = start + Duration::from_millis(100);
    device.update(&settings, &inputs, active);
    assert_eq!(device.level, 0.5);

    inputs.osc.avatar.set("Depth", json!(0.));
    device.update(&settings, &inputs, active + Duration::from_millis(1500));
    assert_eq!(device.level, 1.);
    device.update(&settings, &inputs, active + Duration::from_millis(1501));
    assert_eq!(device.level, 0.25);
}

#[test]
fn intiface_loopback() {
    use std::{net::TcpListener, thread};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = configured(new_link("constant"));
    c["plugins"]["intiface"] = json!({"version":1,"useIntifaceMdns":false,"intifaceAddress":format!("ws://{}",listener.local_addr().unwrap())});
    let shared = Arc::new(Mutex::new(Runtime {
        config: Arc::new(Settings::new(&c)),
        ..Default::default()
    }));
    let worker = shared.clone();
    let handle = thread::spawn(move || super::Intiface.run(worker));
    let socket = listener.accept().unwrap().0;
    socket
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let mut ws = tungstenite::accept(socket).unwrap();
    let read = |ws: &mut tungstenite::WebSocket<std::net::TcpStream>| -> V {
        serde_json::from_slice(&ws.read().unwrap().into_data()).unwrap()
    };
    let hello = read(&mut ws);
    assert_eq!(hello[0]["RequestServerInfo"]["ProtocolVersionMajor"], 4);
    ws.send(json!([{"ServerInfo":{"Id":1}}]).to_string().into())
        .unwrap();
    assert_eq!(read(&mut ws)[0]["RequestDeviceList"]["Id"], 2);
    let raw = fixture(json!({"Vibrate":{"Value":[0,100]}}));
    ws.send(
        json!([
            {"DeviceList":{"Id":2,"Devices":{}}},
            {"DeviceList":{"Id":0,"Devices":raw}},
            {"DeviceList":{"Id":0,"Devices":raw}}
        ])
        .to_string()
        .into(),
    )
    .unwrap();
    assert_eq!(
        read(&mut ws)[0]["OutputCmd"]["Command"]["Vibrate"]["Value"],
        10
    );
    let logs = {
        let mut state = shared.lock().unwrap();
        state.quit = true;
        state.logs.clone()
    };
    handle.join().unwrap();
    assert_eq!(
        logs.iter()
            .filter(|line| line.contains("Intiface connected"))
            .count(),
        1,
        "{logs:?}"
    );
    assert_eq!(
        read(&mut ws)[0]["OutputCmd"]["Command"]["Vibrate"]["Value"],
        0
    );
}

#[test]
fn device_lists_reset_motion_even_when_an_index_is_reused() {
    let mut param = new_link(PARAM);
    param["parameter"] = json!("Depth");
    let mut runtime = Runtime {
        config: Arc::new(Settings::new(&configured(param))),
        ..Default::default()
    };
    let mut list = fixture(json!({"HwPositionWithDuration":{"Value":[0,100]}}));
    let mut inputs = Inputs::default();
    inputs.osc.received_packet();
    inputs.osc.bulk = true;
    inputs.osc.avatar.set("Depth", json!(0.5));
    for i in 0..4 {
        if i == 2 {
            let mut other = list["0"].clone();
            other["DeviceIndex"] = json!(1);
            list["1"] = other;
        } else if i == 3 {
            list["0"]["DeviceName"] = json!("Replacement");
        }
        let devices = devices(&list, &runtime.config).unwrap();
        super::Intiface::replace_devices(&mut runtime, "test", devices);
        let first = &mut runtime.outputs.intiface.devices[0];
        assert_eq!(first.level, 0.);
        assert!(first.links.is_empty());
        assert_eq!(
            first.selection["device"]["DeviceName"],
            list["0"]["DeviceName"]
        );
        first.update(&runtime.config, &inputs, Instant::now());
        assert!(first.level > 0.);
    }
}

#[test]
fn link_edits_only_recompile_the_affected_route() {
    use super::config::new_output;
    let first = "intiface.0.0";
    let second = "intiface.1.0";
    let mut doc = crate::config::defaults();
    doc["outputs"] = json!([new_output(first), new_output(second)]);
    let before = Settings::new(&doc);
    doc["outputs"][0]["links"] = json!([new_link("constant")]);
    doc["outputs"][1]["enabled"] = json!(false);
    let edited = Settings::parse(doc.clone(), false, Some(&before)).unwrap();
    let old = &before.outputs.intiface;
    let new = &edited.outputs.intiface;
    assert!(!Arc::ptr_eq(&old.get(first).route, &new.get(first).route));
    assert!(new.get(first).route.uses("constant"));
    assert!(Arc::ptr_eq(&old.get(second).route, &new.get(second).route));
    assert!(!new.get(second).enabled);

    doc["outputs"].as_array_mut().unwrap().remove(0);
    let mut foreign = new_output(second);
    foreign["plugin"] = json!("unknown");
    foreign["links"] = json!([new_link("systemAudio")]);
    doc["outputs"].as_array_mut().unwrap().push(foreign);
    let shifted = Settings::parse(doc, false, Some(&edited)).unwrap();
    assert!(Arc::ptr_eq(
        &new.get(second).route,
        &shifted.outputs.intiface.get(second).route
    ));
}
