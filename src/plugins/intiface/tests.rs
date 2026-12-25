use super::{
    Intiface,
    devices::{Controller, devices},
};
use crate::plugins::OutputPlugin;
use crate::{
    plugins::{links::new_link, vrchat::config::PARAM},
    runtime::{Inputs, Runtime, Settings},
    tests::{
        configured, fixture,
        intiface::{accept, device_session, read},
    },
};
use serde_json::{Value as V, json};
use std::{
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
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

fn dual_feature(position: &str) -> V {
    fixture(json!({"Oscillate":{"Value":[0,100]}, (position):{"Value":[0,100]}}))
}

fn refresh(state: &mut Runtime, uri: &str, list: &V) {
    let devices = devices(list, &state.config).unwrap();
    Intiface::replace_devices(state, uri, devices);
}

#[test]
fn refresh_preserves_the_stop_until_the_first_position_tick_or_shutdown() {
    for position in ["Position", "HwPositionWithDuration"] {
        for enabled in [true, false] {
            let mut list = dual_feature(position);
            let mut config = configured(new_link("constant"));
            config["outputs"][0]["linear"] = json!({"restingTime":0.});
            let mut state = Runtime::default();
            state.set_config(Some(Arc::new(Settings::new(&config))));
            refresh(&mut state, "test", &list);
            assert_eq!(
                Intiface::tick(&mut state)[0]["Command"]["Oscillate"]["Value"],
                10
            );

            config["outputs"][0]["preferLinear"] = json!(true);
            config["outputs"][0]["enabled"] = json!(enabled);
            state.set_config(Some(Arc::new(Settings::new(&config))));
            // Scanning may produce multiple notifications before the next tick.
            refresh(&mut state, "test", &list);
            // A change to a sibling feature doesn't replace the active one.
            list["0"]["DeviceFeatures"]["1"] = json!({
                "FeatureIndex":1,
                "FeatureDescription":"Sensor"
            });
            refresh(&mut state, "test", &list);
            let controller = &state.outputs.intiface.devices[0];
            assert_eq!(controller.selection["selectedOutput"], position);
            let stop = controller
                .stop()
                .expect("shutdown must stop the previous mode");
            assert_eq!(stop["Command"], json!({"Oscillate":{"Value":0}}));
            let commands = Intiface::tick(&mut state);
            assert_eq!(commands[0], stop);
            assert_eq!(commands.len(), if enabled { 2 } else { 1 });
            if enabled {
                assert_eq!(commands[1]["Command"][position]["Value"], 0);
            }

            refresh(&mut state, "test", &list);
            assert!(state.outputs.intiface.devices[0].stop().is_none());
            assert!(Intiface::tick(&mut state).is_empty());
            if !enabled {
                config["outputs"][0]["enabled"] = json!(true);
                state.set_config(Some(Arc::new(Settings::new(&config))));
                let resumed = Intiface::tick(&mut state);
                assert_eq!(resumed.len(), 1);
                assert_eq!(resumed[0]["Command"][position]["Value"], 0);
                assert!(Intiface::tick(&mut state).is_empty());
            }
        }
    }
}

#[test]
fn replacement_features_never_inherit_a_pending_stop() {
    for replacement in ["device", "feature", "server", "reconnect", "removed"] {
        let mut list = dual_feature("Position");
        let mut config = configured(new_link("constant"));
        let mut state = Runtime::default();
        state.set_config(Some(Arc::new(Settings::new(&config))));
        refresh(&mut state, "test", &list);
        Intiface::tick(&mut state);
        config["outputs"][0]["preferLinear"] = json!(true);
        state.set_config(Some(Arc::new(Settings::new(&config))));
        let mut uri = "test";
        match replacement {
            "device" => list["0"]["DeviceName"] = json!("Other"),
            "feature" => list["0"]["DeviceFeatures"]["0"]["FeatureDescription"] = json!("Other"),
            "server" => uri = "other",
            "reconnect" => assert!(Intiface::disconnect(&mut state)),
            "removed" => refresh(&mut state, uri, &json!({})),
            _ => unreachable!(),
        }
        refresh(&mut state, uri, &list);
        assert!(
            state.outputs.intiface.devices[0].stop().is_none(),
            "{replacement}"
        );
        assert!(Intiface::tick(&mut state).is_empty(), "{replacement}");
    }
}

#[test]
fn refreshed_session_sends_the_stop_before_position_over_websocket() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut doc = configured(new_link("constant"));
    doc["plugins"]["intiface"] = fixed_connection(&server);
    let shared = Arc::new(Mutex::new(Runtime {
        config: Arc::new(Settings::new(&doc)),
        ..Default::default()
    }));
    let worker = shared.clone();
    let handle = thread::spawn(move || Intiface.run(worker));
    let list = dual_feature("Position");
    let mut ws = device_session(&server, &list);
    assert_eq!(
        read(&mut ws)[0]["OutputCmd"]["Command"]["Oscillate"]["Value"],
        10
    );
    doc["outputs"][0]["preferLinear"] = json!(true);
    shared
        .lock()
        .unwrap()
        .set_config(Some(Arc::new(Settings::new(&doc))));
    ws.send(
        json!([{"DeviceList":{"Id":0,"Devices":list}}])
            .to_string()
            .into(),
    )
    .unwrap();
    let mut commands = Vec::new();
    while commands.len() < 2 {
        let packet = read(&mut ws);
        if packet[0].get("StartScanning").is_some() {
            break;
        }
        let command = &packet[0]["OutputCmd"]["Command"];
        if command["Oscillate"]["Value"] != 10 {
            commands.push(command.clone());
        }
    }
    shared.lock().unwrap().quit = true;
    handle.thread().unpark();
    handle.join().unwrap();
    assert_eq!(
        commands,
        [
            json!({"Oscillate":{"Value":0}}),
            json!({"Position":{"Value":0}})
        ]
    );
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

fn fixed_connection(listener: &TcpListener) -> V {
    json!({
        "version": 1,
        "useIntifaceMdns": false,
        "intifaceAddress": format!("ws://{}", listener.local_addr().unwrap())
    })
}

fn fixed_settings(listener: &TcpListener) -> Arc<Settings> {
    let mut doc = crate::config::defaults();
    doc["plugins"]["intiface"] = fixed_connection(listener);
    Arc::new(Settings::new(&doc))
}

#[test]
fn changing_servers_cancels_incomplete_handshakes() {
    use std::io::{BufRead, BufReader};

    let first = TcpListener::bind("127.0.0.1:0").unwrap();
    let second = TcpListener::bind("127.0.0.1:0").unwrap();
    let third = TcpListener::bind("127.0.0.1:0").unwrap();
    let shared = Arc::new(Mutex::new(Runtime {
        config: fixed_settings(&first),
        ..Default::default()
    }));
    let worker = shared.clone();
    let handle = thread::spawn(move || super::Intiface.run(worker));

    // Withhold the HTTP upgrade, then the Intiface ServerInfo reply.
    // Each switch must finish well before the three-second connect timeout.
    let timeout = Duration::from_millis(1500);
    let mut stalled = BufReader::new(accept(&first, timeout));
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") {
        assert_ne!(stalled.read_line(&mut request).unwrap(), 0);
    }
    assert!(request.starts_with("GET "));
    shared
        .lock()
        .unwrap()
        .set_config(Some(fixed_settings(&second)));
    let mut pending = tungstenite::accept(accept(&second, timeout)).unwrap();
    assert_eq!(read(&mut pending)[0]["RequestServerInfo"]["Id"], 1);
    assert_eq!(stalled.read_line(&mut request).unwrap(), 0);
    shared
        .lock()
        .unwrap()
        .set_config(Some(fixed_settings(&third)));
    let mut active = tungstenite::accept(accept(&third, timeout)).unwrap();
    assert_eq!(read(&mut active)[0]["RequestServerInfo"]["Id"], 1);
    assert!(pending.read().unwrap().is_close());
    shared.lock().unwrap().quit = true;
    handle.join().unwrap();
}

#[test]
fn cancelling_tls_does_not_wait_for_the_server() {
    use std::{io::Read, sync::mpsc};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("wss://{}", listener.local_addr().unwrap());
    let (cancel, cancelled) = mpsc::channel();
    let handle = thread::spawn(move || {
        super::transport::connect(&uri, || cancelled.try_recv().is_ok())
            .unwrap()
            .is_none()
    });
    let mut peer = accept(&listener, Duration::from_secs(2));
    // Wait until TLS has started, then leave the ClientHello unanswered.
    let mut data = [0; 4096];
    assert!(peer.read(&mut data).unwrap() > 0);
    let start = Instant::now();
    cancel.send(()).unwrap();
    assert!(handle.join().unwrap());
    assert!(start.elapsed() < Duration::from_millis(1500));
}

#[test]
fn switching_to_position_while_disabled_writes_once_on_resume() {
    let caps = json!({"Oscillate":{"Value":[0,100]},"Position":{"Value":[0,100]}});
    let (mut device, settings, mut inputs) = depth_controller(caps, json!({}));
    let mut doc = (*settings.document).clone();
    inputs.osc.avatar.set("Depth", json!(1.));
    let mut now = Instant::now();
    let mut tick = |doc: &V| {
        now += Duration::from_millis(67);
        device.update(&Settings::new(doc), &inputs, now)
    };
    assert_eq!(tick(&doc)[0]["Command"]["Oscillate"]["Value"], 100);
    doc["outputs"][0]["enabled"] = json!(false);
    assert_eq!(tick(&doc)[0]["Command"]["Oscillate"]["Value"], 0);
    doc["outputs"][0]["preferLinear"] = json!(true);
    assert_eq!(tick(&doc)[0]["Command"], json!({"Oscillate":{"Value":0}}));
    assert!(tick(&doc).is_empty());
    doc["outputs"][0]["enabled"] = json!(true);
    assert_eq!(tick(&doc)[0]["Command"], json!({"Position":{"Value":0}}));
    assert!(tick(&doc).is_empty());
}

#[test]
fn velocity_bounds_work_in_either_order() {
    for speed in [-3., 3.] {
        let (mut device, settings, mut inputs) = depth_controller(
            json!({"HwPositionWithDuration":{"Value":[0,100]}}),
            json!({"maxv":speed}),
        );
        inputs.osc.avatar.set("Depth", json!(0.25));
        let commands = device.update(&settings, &inputs, Instant::now());
        assert_eq!(
            commands[0]["Command"]["HwPositionWithDuration"]["Value"],
            75
        );
    }
}

#[test]
fn unrelated_errors_do_not_complete_or_fail_handshake_requests() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let shared = Arc::new(Mutex::new(Runtime {
        config: fixed_settings(&listener),
        ..Default::default()
    }));
    let worker = shared.clone();
    let handle = thread::spawn(move || super::Intiface.run(worker));
    let mut ws = tungstenite::accept(accept(&listener, Duration::from_secs(2))).unwrap();
    assert_eq!(read(&mut ws)[0]["RequestServerInfo"]["Id"], 1);
    let hello = json!([
        {"Error":{"Id":0,"ErrorMessage":"Unsolicited"}},
        {"ServerInfo":{"Id":1}}
    ]);
    ws.send(hello.to_string().into()).unwrap();
    assert_eq!(read(&mut ws)[0]["RequestDeviceList"]["Id"], 2);
    let raw = fixture(json!({"Vibrate":{"Value":[0,100]}}));
    let list = json!([
        {"Error":{"Id":1,"ErrorMessage":"Late reply"}},
        {"DeviceList":{"Id":2,"Devices":raw}}
    ]);
    ws.send(list.to_string().into()).unwrap();
    assert!(read(&mut ws)[0]["OutputCmd"].is_object());
    shared.lock().unwrap().quit = true;
    handle.join().unwrap();
    let s = shared.lock().unwrap();
    for msg in ["Unsolicited", "Late reply"] {
        assert!(s.logs.iter().any(|line| line.contains(msg)));
    }
}

#[test]
fn rejected_scan_retries_without_sending_a_stop() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let shared = Arc::new(Mutex::new(Runtime {
        config: fixed_settings(&listener),
        ..Default::default()
    }));
    let worker = shared.clone();
    let handle = thread::spawn(move || super::Intiface.run(worker));
    let mut ws = tungstenite::accept(accept(&listener, Duration::from_secs(2))).unwrap();
    assert_eq!(read(&mut ws)[0]["RequestServerInfo"]["Id"], 1);
    ws.send(json!([{"ServerInfo":{"Id":1}}]).to_string().into())
        .unwrap();
    assert_eq!(read(&mut ws)[0]["RequestDeviceList"]["Id"], 2);
    ws.send(
        json!([{"DeviceList":{"Id":2,"Devices":{}}}])
            .to_string()
            .into(),
    )
    .unwrap();
    assert_eq!(read(&mut ws)[0]["StartScanning"]["Id"], 3);
    ws.send(
        json!([{"Error":{"Id":3,"ErrorMessage":"Busy"}}])
            .to_string()
            .into(),
    )
    .unwrap();
    assert_eq!(read(&mut ws)[0]["StartScanning"]["Id"], 4);
    shared.lock().unwrap().quit = true;
    handle.join().unwrap();
}

#[test]
fn intiface_loopback() {
    check_loopback_stop(false);
}

#[test]
fn invalid_config_stops_the_active_intiface_session() {
    check_loopback_stop(true);
}

fn check_loopback_stop(invalidate: bool) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = configured(new_link("constant"));
    let uri = format!("ws://{}", listener.local_addr().unwrap());
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    other.set_nonblocking(true).unwrap();
    // Both endpoints are isolated on loopback. Present the other one first
    // as an ordinary advertisement without an explicit loopback alias.
    let advertised = format!("ws://localhost:{}", other.local_addr().unwrap().port());
    c["plugins"]["intiface"] = json!({
        "version": 1,
        "useIntifaceMdns": !invalidate,
        "intifaceAddress": uri
    });
    let shared = Arc::new(Mutex::new(Runtime {
        config: Arc::new(Settings::new(&c)),
        ..Default::default()
    }));
    shared.lock().unwrap().outputs.intiface.servers = vec![advertised, uri.clone()];
    let worker = shared.clone();
    let handle = thread::spawn(move || super::Intiface.run(worker));
    let socket = accept(&listener, Duration::from_secs(4));
    assert!(other.accept().is_err(), "unexpected server selected");
    let mut ws = tungstenite::accept(socket).unwrap();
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
    let start = Instant::now();
    let mut times = vec![Duration::ZERO];
    while times.len() < 9 {
        let packet = read(&mut ws);
        if let Some(command) = packet[0].get("OutputCmd") {
            assert_eq!(command["Command"]["Vibrate"]["Value"], 10);
            times.push(start.elapsed());
        }
    }
    println!("Intiface loopback command times: {times:?}");
    assert!(start.elapsed() < Duration::from_secs(3), "{times:?}");
    let logs = {
        let mut state = shared.lock().unwrap();
        assert_eq!(state.outputs.intiface.uri.as_ref(), Some(&uri));
        if invalidate {
            state.set_config(None);
        } else {
            state.quit = true;
        }
        state.logs.clone()
    };
    let stop = (0..60)
        .map(|_| read(&mut ws))
        .find(|packet| packet[0]["OutputCmd"]["Command"]["Vibrate"]["Value"] == 0)
        .expect("the session must send a final stop");
    shared.lock().unwrap().quit = true;
    handle.thread().unpark();
    handle.join().unwrap();
    assert_eq!(
        logs.iter()
            .filter(|line| line.contains("Intiface connected"))
            .count(),
        1,
        "{logs:?}"
    );
    assert_eq!(stop[0]["OutputCmd"]["Command"]["Vibrate"]["Value"], 0);
    assert!(shared.lock().unwrap().traffic.commands >= 10);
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
