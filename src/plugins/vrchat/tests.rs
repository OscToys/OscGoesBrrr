use super::{
    OscSession, OscStatus, QueryStatus,
    diagnostics::Warning,
    osc::{receive, send},
    oscquery::{announcement, discover, http, query, query_agent},
};
use crate::runtime::{Runtime, Shared};
use rosc::{OscMessage, OscPacket, OscType};
use serde_json::{Value as V, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, UdpSocket},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[test]
fn oscquery_announcement_preserves_wire_format() {
    // Historical OSCQuery announcement for "OGB" on port 33776.
    let expected = b"\x00\x00\x84\x00\x00\x00\x00\x01\x00\x00\x00\x03\
        \x08_oscjson\x04_tcp\x05local\x00\x00\x0c\x00\x01\x00\x00\x00\x78\x00\x19\
        \x03OGB\x08_oscjson\x04_tcp\x05local\x00\
        \x03OGB\x08_oscjson\x04_tcp\x05local\x00\x00\x21\x80\x01\x00\x00\x00\x78\x00\x17\
        \x00\x00\x00\x00\x83\xf0\x03OGB\x07oscjson\x03tcp\x00\
        \x03OGB\x08_oscjson\x04_tcp\x05local\x00\x00\x10\x80\x01\x00\x00\x00\x78\x00\x0a\
        \x09txtvers=1\
        \x03OGB\x07oscjson\x03tcp\x00\x00\x01\x80\x01\x00\x00\x00\x78\x00\x04\
        \x7f\x00\x00\x01";
    assert_eq!(announcement(33776), expected);
}

#[test]
fn oscquery_http_and_udp() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = server.local_addr().unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    udp.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let port = udp.local_addr().unwrap().port();
    let worker = thread::spawn(move || {
        for _ in 0..2 {
            let (stream, _) = server.accept().unwrap();
            http(stream, port).unwrap();
        }
    });
    let agent = query_agent();
    let host = query(&agent, &addr.to_string(), "?HOST_INFO").unwrap();
    assert_eq!(host["OSC_PORT"], port);
    assert_eq!(host["OSC_TRANSPORT"], "UDP");
    let root = query(&agent, &addr.to_string(), "").unwrap();
    assert_eq!(
        root["CONTENTS"]["avatar"]["CONTENTS"]["change"]["ACCESS"],
        2
    );
    worker.join().unwrap();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    send(
        &sender,
        udp.local_addr().unwrap(),
        "OGB/Touch/Test/Others",
        OscType::Float(0.5),
    );
    let mut buf = [0; 2048];
    let len = udp.recv(&mut buf).unwrap();
    let mut state = Runtime::default();
    receive(
        &mut state,
        rosc::decoder::decode_udp(&buf[..len]).unwrap().1,
    );
    assert_eq!(state.inputs.osc.avatar.params["OGB/Touch/Test/Others"], 0.5);
    assert_eq!(
        state.inputs.osc.avatar.ids(),
        vec![(super::config::TOUCH, "Test")]
    );
    receive(
        &mut state,
        OscPacket::Message(OscMessage {
            addr: "/avatar/change".into(),
            args: vec![],
        }),
    );
    assert!(state.inputs.osc.avatar.params.is_empty());
    assert!(!state.inputs.osc.active() && !state.inputs.osc.bulk);
    assert_eq!(state.inputs.osc.generation, 1);
}

fn serve(listener: TcpListener, responses: impl IntoIterator<Item = V>) {
    listener.set_nonblocking(true).unwrap();
    for body in responses {
        let start = Instant::now();
        let mut socket = loop {
            if let Ok((socket, _)) = listener.accept() {
                break socket;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
        };
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut req = BufReader::new(&socket);
        let mut header = String::new();
        while req.read_line(&mut header).unwrap() != 0 && !header.ends_with("\r\n\r\n") {}
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.to_string().len()
        )
        .unwrap();
    }
}

fn query_state(hosts: Vec<String>) -> Shared {
    let mut state = Runtime::default();
    state.inputs.osc.candidates = hosts;
    state.inputs.osc.reset();
    state.inputs.osc.last_packet = Some(Instant::now());
    Arc::new(Mutex::new(state))
}

fn await_bulk(state: &Shared, worker: thread::JoinHandle<()>) {
    for _ in 0..200 {
        if state.lock().unwrap().inputs.osc.bulk {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    state.lock().unwrap().quit = true;
    worker.thread().unpark();
    worker.join().unwrap();
    assert!(state.lock().unwrap().inputs.osc.bulk);
}

#[test]
fn bulk_does_not_overwrite_live_values() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let state = query_state(vec![server.local_addr().unwrap().to_string()]);
    state
        .lock()
        .unwrap()
        .inputs
        .osc
        .avatar
        .set("Test", json!(2));
    let shared = state.clone();
    let client = thread::spawn(move || discover(shared));
    serve(
        server,
        [
            json!({"NAME":"VRChat-Client-Test","OSC_IP":"127.0.0.1","OSC_PORT":9000}),
            json!({"CONTENTS":{"a":{"FULL_PATH":"/avatar/parameters/Test","VALUE":[1]},"b":{"FULL_PATH":"/avatar/parameters/Other","VALUE":[true]}}}),
        ],
    );
    await_bulk(&state, client);
    let s = state.lock().unwrap();
    assert!(s.inputs.osc.active());
    assert_eq!(s.inputs.osc.avatar.params["Test"], 2);
    assert_eq!(s.inputs.osc.avatar.params["Other"], true);
}

#[test]
fn changing_query_hosts_replaces_old_avatar_values() {
    let first = TcpListener::bind("127.0.0.1:0").unwrap();
    let second = TcpListener::bind("127.0.0.1:0").unwrap();
    let hosts = vec![
        first.local_addr().unwrap().to_string(),
        second.local_addr().unwrap().to_string(),
    ];
    let state = query_state(hosts.clone());
    let shared = state.clone();
    let client = thread::spawn(move || discover(shared));
    let host = json!({"NAME":"VRChat-Client-Test","OSC_IP":"127.0.0.1","OSC_PORT":9000});
    let value = |index: u32| json!({"CONTENTS":{"a":{"FULL_PATH":"/avatar/parameters/Test","VALUE":[index]}}});
    // Stop advertising a valid host after the first bulk response.
    serve(first, [host.clone(), value(0), json!({})]);
    serve(second, [host, value(1)]);
    await_bulk(&state, client);
    let s = state.lock().unwrap();
    assert_eq!(s.inputs.osc.connected_endpoint().unwrap().0, hosts[1]);
    assert_eq!(s.inputs.osc.avatar.params["Test"], 1);
    assert!(!s.inputs.osc.active());
}

#[test]
fn reconnect_keeps_live_values_and_new_sessions_reject_delayed_replies() {
    let mut osc = OscSession::default();
    osc.reset();
    osc.avatar.set("Live", json!(1));
    let target = "127.0.0.1:9000".parse().unwrap();
    assert!(osc.select("first", target));
    let request = osc.generation;
    osc.query = QueryStatus::NotFound;
    assert!(!osc.select("first", target));
    assert_eq!(osc.avatar.params["Live"], 1);
    assert_eq!(osc.generation, request);
    assert!(osc.select("second", target));
    assert!(!osc.merge(request, vec![("Old".into(), json!(2))]));
    assert!(osc.avatar.params.is_empty());
    let next = osc.generation;
    osc.reset();
    assert!(!osc.merge(next, vec![]));
    assert!(!osc.bulk);
}

#[test]
fn diagnostics_track_packets_independently_of_bulk_data() {
    use crate::runtime::SnapshotRequest::Home;
    let mut state = Runtime::default();
    assert_eq!(
        state.snapshot(Home).views.vrchat.osc,
        OscStatus::SocketStarting
    );
    state.inputs.osc.ports = Some((33776, 33776));
    state
        .inputs
        .osc
        .select("127.0.0.1:9001", "127.0.0.1:9000".parse().unwrap());
    assert_eq!(
        state.snapshot(Home).views.vrchat.osc,
        OscStatus::WaitingForFirstPacket
    );
    state.inputs.osc.last_packet = Some(Instant::now());
    let fresh = state.snapshot(Home);
    assert_eq!(fresh.views.vrchat.osc, OscStatus::Connected);
    assert_eq!(
        fresh.views.vrchat.query,
        QueryStatus::Connected {
            query_port: Some(9001),
            osc_port: Some(9000),
        }
    );
    assert!(!fresh.views.vrchat.bulk && !state.inputs.osc.active());
    state.inputs.osc.bulk = true;
    assert!(state.changed(Home, &fresh));
    assert!(state.inputs.osc.active());
    state.inputs.osc.reset();
    assert_eq!(state.snapshot(Home).views.vrchat.osc, OscStatus::Connected);
    state.inputs.osc.last_packet = Some(Instant::now() - Duration::from_secs(16));
    assert_eq!(state.snapshot(Home).views.vrchat.osc, OscStatus::Stale);
}

#[test]
fn parameter_changes_only_refresh_pages_that_use_them() {
    use crate::runtime::SnapshotRequest::{Home, Logs, Parameters};
    let mut state = Runtime::default();
    state.inputs.osc.last_packet = Some(Instant::now());
    state.inputs.osc.bulk = true;
    for i in 0..1500 {
        state.inputs.osc.avatar.set(&format!("Param{i}"), json!(i));
    }
    state
        .inputs
        .osc
        .avatar
        .set("OGB/Touch/Test/Others", json!(0.5));
    let home = state.snapshot(Home);
    let debugger = state.snapshot(Parameters);
    assert_eq!(home.views.vrchat.zones.len(), 1);
    assert!(
        home.views.debugger.params.is_empty()
            && state.snapshot(Logs).views.debugger.params.is_empty()
    );
    assert_eq!(debugger.views.debugger.params.len(), 1501);
    assert!(debugger.views.vrchat.zones.is_empty());
    state.inputs.osc.avatar.set("Param0", json!(0));
    assert!(!state.changed(Parameters, &debugger));
    state.inputs.osc.avatar.set("Param0", json!(1));
    assert!(state.changed(Parameters, &debugger));
    assert!(!state.changed(Home, &home));
    state
        .inputs
        .osc
        .avatar
        .set("OGB/HapticsDisabled", json!(true));
    assert!(state.changed(Home, &home));
    let home = state.snapshot(Home);
    assert!(
        home.views
            .vrchat
            .warnings()
            .any(|w| *w == Warning::HapticsDisabled)
    );
    state.inputs.osc.reset();
    assert!(state.changed(Home, &home));
    assert!(state.snapshot(Parameters).views.debugger.params.is_empty());
}

#[test]
fn diagnostics_and_avatar_warnings_change_independently() {
    use super::diagnostics::Diagnostics;
    use crate::runtime::SnapshotRequest::Home;
    let mut state = Runtime::default();
    state.inputs.osc.last_packet = Some(Instant::now());
    state.inputs.osc.bulk = true;
    state
        .inputs
        .osc
        .avatar
        .set("OGB/Touch/Test/Others", json!(0.5));
    state.inputs.osc.diagnostics = Arc::new(Diagnostics {
        warnings: vec![Warning::NoLogs],
        ..Default::default()
    });
    let home = state.snapshot(Home);
    assert!(home.views.vrchat.warnings().any(|w| *w == Warning::NoLogs));
    assert!(
        home.views
            .vrchat
            .warnings()
            .any(|w| *w == Warning::Outdated)
    );
    assert!(!state.changed(Home, &home));

    Arc::make_mut(&mut state.inputs.osc.diagnostics).warnings[0] = Warning::Logging;
    assert!(state.changed(Home, &home));
    let home = state.snapshot(Home);
    assert!(!home.views.vrchat.warnings().any(|w| *w == Warning::NoLogs));
    assert!(home.views.vrchat.warnings().any(|w| *w == Warning::Logging));

    state.inputs.osc.avatar.set("OGB/Version/11", json!(true));
    assert!(state.changed(Home, &home));
    let home = state.snapshot(Home);
    assert_eq!(
        home.views.vrchat.warnings().collect::<Vec<_>>(),
        [&Warning::Logging]
    );
    state.outputs.intiface.off_subnet = true;
    assert!(state.changed(Home, &home));
    assert!(state.snapshot(Home).views.vrchat == home.views.vrchat);
}

#[test]
fn avatar_change_between_ticks_starts_fresh_movement_history() {
    use super::config::TOUCH;
    use crate::{
        plugins::links::new_link,
        routing::{Route, Router},
    };

    let mut state = Runtime::default();
    let route = Route::new(&json!([new_link(TOUCH)]));
    let mut router = Router::default();
    let mut levels = Vec::new();
    let mut tick = |s: &Runtime| router.route(&route, &s.inputs, 100., false, &mut levels);
    let path = "OGB/Touch/Zone/Others";
    for value in [0.25, 0.75] {
        state.inputs.osc.received_packet();
        receive(
            &mut state,
            OscPacket::Message(OscMessage {
                addr: "/avatar/change".into(),
                args: vec![],
            }),
        );
        // OSCQuery can finish before the next device tick sees the reset.
        let osc = &mut state.inputs.osc;
        assert!(osc.merge(osc.generation, vec![(path.into(), json!(value))]));
        assert_eq!(tick(&state), (0., false));
    }
    state.inputs.osc.avatar.set(path, json!(0.5));
    assert_eq!(tick(&state), (0.5, true));
    assert_eq!(tick(&state), (0., false));
}

#[test]
fn contacts_and_native_velocity() {
    use super::{Source, config::SOCKET};
    use crate::plugins::links::new_link;
    let mut osc = OscSession::default();
    osc.received_packet();
    osc.bulk = true;
    let mut link = new_link(SOCKET);
    osc.avatar.set("TPS_Internal/Orf/old/Depth_In", json!(0.3));
    assert_eq!(
        osc.samples(&Source::new(SOCKET, &link).unwrap(), false)[0].value,
        0.3
    );
    for (key, v) in [
        ("DepthOthers", 0.8),
        ("DepthRadius", 0.5),
        ("DepthOthers_PointSeparation", 0.2),
        ("DepthOthers_SenderLossyScaleZ", 0.4),
        ("DepthOthers_CollisionTag_SPS/Plug/Root", 1.),
        ("DepthOthers_SenderVelocityMagnitude", 0.2),
    ] {
        osc.avatar.set(&format!("OGB/Socket/Test/{key}"), json!(v));
    }
    osc.avatar.set("EyeHeightAsMeters", json!(0.75));
    assert_eq!(osc.avatar.ids(), vec![(SOCKET, "Test")]);
    link["plugs"]["mode"] = json!("movement");
    let samples = osc.samples(&Source::new(SOCKET, &link).unwrap(), false);
    assert_eq!(samples[1].value, 0.4);
    assert!(!samples[1].differentiate);
    assert_eq!(
        osc.samples(&Source::new(SOCKET, &link).unwrap(), true)[0].value,
        0.5
    );
    link["filter"]["exclude"] = json!(["Test"]);
    assert!(
        osc.samples(&Source::new(SOCKET, &link).unwrap(), false)
            .is_empty()
    );
}
