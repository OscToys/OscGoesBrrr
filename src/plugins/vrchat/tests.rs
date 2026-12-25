use super::{
    OscSession, OscStatus, QueryStatus,
    diagnostics::Warning,
    osc::{receive, send, send_feedback},
    oscquery::{announcement, discover, http, parameters, query, query_agent},
};
use crate::runtime::{Runtime, Shared};
use rosc::{OscMessage, OscPacket, OscType};
use serde_json::{Value as V, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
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

fn accept_query(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let start = Instant::now();
    let socket = loop {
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
    socket
}

fn serve(listener: TcpListener, responses: impl IntoIterator<Item = V>) {
    for body in responses {
        let mut socket = accept_query(&listener);
        if body.is_null() {
            socket
                .write_all(
                    b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
            continue;
        }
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
    state.inputs.osc.received_packet();
    Arc::new(Mutex::new(state))
}

fn query_workers(state: &Shared) -> [thread::JoinHandle<()>; 2] {
    [discover, parameters].map(|run| {
        let shared = state.clone();
        thread::spawn(move || run(shared))
    })
}

fn await_bulk_and_stop(state: &Shared, workers: impl IntoIterator<Item = thread::JoinHandle<()>>) {
    for _ in 0..200 {
        if state.lock().unwrap().inputs.osc.bulk {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    state.lock().unwrap().quit = true;
    for worker in workers {
        worker.thread().unpark();
        worker.join().unwrap();
    }
    assert!(state.lock().unwrap().inputs.osc.bulk);
}

#[test]
fn a_reopened_stream_waits_for_a_message_before_loading_parameters() {
    let mut osc = OscSession::default();
    let target = "127.0.0.1:9000".parse().unwrap();
    osc.select("first", target);
    assert!(osc.parameter_request().is_none());
    osc.received_packet();
    let (_, first) = osc.parameter_request().unwrap();
    osc.end_stream();
    assert!(!osc.merge(first, vec![("Old".into(), json!(1))]));
    assert!(!osc.merge(osc.generation, vec![]));
    assert!(osc.parameter_request().is_none());
    osc.received_packet();
    assert!(!osc.active());
    let (host, next) = osc.parameter_request().unwrap();
    assert_eq!(host, "first");
    assert_ne!(first, next);
    assert!(osc.merge(next, vec![("New".into(), json!(2))]));
    assert_eq!(osc.active_avatar().params["New"], 2);
    assert!(!osc.active_avatar().params.contains_key("Old"));
}

#[test]
fn empty_bundles_do_not_extend_or_restore_freshness() {
    let mut state = Runtime::default();
    let old = Instant::now() - Duration::from_secs(16);
    state.inputs.osc.avatar.set("Held", json!(1));
    state.inputs.osc.bulk = true;
    state.inputs.osc.last_packet = Some(old);
    let bundle = |content| {
        OscPacket::Bundle(rosc::OscBundle {
            timetag: (0, 1).into(),
            content,
        })
    };
    for empty in [bundle(vec![]), bundle(vec![bundle(vec![])])] {
        let wire = rosc::encoder::encode(&empty).unwrap();
        receive(&mut state, rosc::decoder::decode_udp(&wire).unwrap().1);
        assert_eq!(state.inputs.osc.last_packet, Some(old));
        assert!(state.inputs.osc.active_avatar().params.is_empty());
        assert_eq!(state.traffic.osc, 0);
    }
    let message = OscPacket::Message(OscMessage {
        addr: "/avatar/parameters/Other".into(),
        args: vec![OscType::Float(0.5)],
    });
    receive(&mut state, bundle(vec![bundle(vec![message])]));
    assert_eq!(state.traffic.osc, 1);
    assert_eq!(state.inputs.osc.active_avatar().params["Other"], 0.5);
}

#[test]
fn haptics_warning_accepts_boolean_and_numeric_flags() {
    let mut state = Runtime::default();
    let flag = "OGB/HapticsDisabled";
    for (input, disabled) in [
        (OscType::Bool(true), true),
        (OscType::Int(1), true),
        (OscType::Float(1.), true),
        (OscType::Double(0.5), false),
        (OscType::String("1".into()), false),
    ] {
        let msg = OscMessage {
            addr: format!("/avatar/parameters/{flag}"),
            args: vec![input],
        };
        receive(&mut state, OscPacket::Message(msg));
        assert_eq!(state.inputs.osc.avatar.haptics_disabled(), disabled);
    }
    let osc = &mut state.inputs.osc;
    osc.avatar_changed();
    assert!(osc.merge(osc.generation, vec![(flag.into(), json!(1.0))]));
    assert!(osc.avatar.haptics_disabled());
}

fn receive_parameter(state: &mut Runtime, key: &str, args: Vec<OscType>) {
    let packet = OscPacket::Message(OscMessage {
        addr: format!("/avatar/parameters/{key}"),
        args,
    });
    let wire = rosc::encoder::encode(&packet).unwrap();
    receive(state, rosc::decoder::decode_udp(&wire).unwrap().1);
}

#[test]
fn explicit_osc_values_replace_both_the_debugger_and_routed_value() {
    use super::Source;
    use crate::runtime::SnapshotRequest::Parameters;

    let mut state = Runtime::default();
    let source = Source::Parameter("Test".into());
    state.inputs.osc.bulk = true;
    for (args, displayed, level) in [
        (vec![], json!(0.75), 0.75),
        (vec![OscType::Nil], V::Null, 0.),
        (vec![OscType::Long(0)], json!("0"), 0.),
        (vec![OscType::Long(1)], json!("1"), 0.),
        (vec![OscType::Inf], json!(1), 1.),
        (vec![OscType::Blob(vec![1, 2])], V::Null, 0.),
        (vec![OscType::Char('A')], json!("A"), 0.),
    ] {
        receive_parameter(&mut state, "Test", vec![OscType::Float(0.75)]);
        receive_parameter(&mut state, "Test", args);
        let debugger = state.snapshot(Parameters).views.debugger;
        assert_eq!(debugger.params[0].1, displayed);
        assert_eq!(state.inputs.osc.samples(&source, false)[0].value, level);
    }
    state.inputs.osc.avatar_changed();
    receive_parameter(&mut state, "Test", vec![OscType::Nil]);
    let osc = &mut state.inputs.osc;
    assert!(osc.merge(osc.generation, vec![("Test".into(), json!(0.75))]));
    assert_eq!(osc.samples(&source, false)[0].value, 0.);
}

#[test]
fn contact_history_begins_when_parameters_become_visible() {
    use super::config::SOCKET;
    use crate::{
        plugins::links::new_link,
        routing::{Route, Router},
    };

    const ROOT: &str = "OGB/Orf/Test/PenOthersNewRoot";
    const TIP: &str = "OGB/Orf/Test/PenOthersNewTip";
    let route = Route::new(&json!([new_link(SOCKET)]));
    for before_bulk in [true, false] {
        let mut router = Router::default();
        let mut state = Runtime::default();
        let mut tick = |s: &Runtime| {
            router
                .route(&route, &s.inputs, 66., false, &mut Vec::new())
                .0
        };
        let put = |s: &mut Runtime, key, value| {
            receive_parameter(s, key, vec![OscType::Float(value)]);
        };
        put(&mut state, "Held", 0.25);
        if !before_bulk {
            assert!(state.inputs.osc.merge(0, vec![]));
        }
        put(&mut state, ROOT, 0.5);
        put(&mut state, TIP, 1.);
        put(&mut state, ROOT, 0.875);
        if before_bulk {
            assert!(state.inputs.osc.merge(0, vec![(ROOT.into(), json!(0.5))]));
            assert_eq!(tick(&state), 0.);
        } else {
            assert_eq!(tick(&state), 0.75);
        }
        state.inputs.osc.last_packet = Some(Instant::now() - Duration::from_secs(16));
        assert_eq!(tick(&state), 0.);
        put(&mut state, "Voice", 0.1);
        assert_eq!(tick(&state), 0.);
        assert_eq!(state.inputs.osc.active_avatar().params["Held"], 0.25);
        assert_eq!(state.inputs.osc.active_avatar().params[ROOT], 0.875);
        put(&mut state, ROOT, 0.9375);
        assert_eq!(tick(&state), 0.5);

        // Resume with a root message. The last known root and tip must seed
        // the new measurement before this first movement is applied.
        put(&mut state, ROOT, 0.75);
        state.inputs.osc.last_packet = Some(Instant::now() - Duration::from_secs(16));
        put(&mut state, ROOT, 0.875);
        assert_eq!(tick(&state), 0.5);
    }
}

#[test]
fn a_pause_between_ticks_starts_new_contact_motion_history() {
    use super::config::TOUCH;
    use crate::{
        plugins::links::new_link,
        routing::{Route, Router},
    };
    let mut state = Runtime::default();
    let mut router = Router::default();
    let route = Route::new(&json!([new_link(TOUCH)]));
    let mut tick = |s: &Runtime| {
        router
            .route(&route, &s.inputs, 100., false, &mut Vec::new())
            .0
    };
    let key = "OGB/Touch/Test/Others";
    state.inputs.osc.bulk = true;
    receive_parameter(&mut state, key, vec![OscType::Float(0.25)]);
    assert_eq!(tick(&state), 0.);
    state.inputs.osc.last_packet = Some(Instant::now() - Duration::from_secs(16));
    receive_parameter(&mut state, key, vec![OscType::Float(0.75)]);
    assert_eq!(tick(&state), 0.);
    receive_parameter(&mut state, key, vec![OscType::Float(0.5)]);
    assert_eq!(tick(&state), 0.5);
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
    let client = query_workers(&state);
    serve(
        server,
        [
            json!({"NAME":"VRChat-Client-Test","OSC_IP":"127.0.0.1","OSC_PORT":9000}),
            json!({"CONTENTS":{"a":{"FULL_PATH":"/avatar/parameters/Test","VALUE":[1]},"b":{"FULL_PATH":"/avatar/parameters/Other","VALUE":[true]}}}),
        ],
    );
    await_bulk_and_stop(&state, client);
    let s = state.lock().unwrap();
    assert!(s.inputs.osc.active());
    assert_eq!(s.inputs.osc.avatar.params["Test"], 2);
    assert_eq!(s.inputs.osc.avatar.params["Other"], true);
}

#[test]
fn bulk_accepts_a_slow_response_and_keeps_live_values() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (state, worker) = start_bulk(&listener);
    let mut socket = accept_query(&listener);
    let body = json!({"CONTENTS":{
        "a":{"FULL_PATH":"/avatar/parameters/Test","VALUE":[0.25]},
        "b":{"FULL_PATH":"/avatar/parameters/Other","VALUE":[0.75]}
    }})
    .to_string();
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    thread::sleep(Duration::from_millis(2500));
    receive_parameter(&mut state.lock().unwrap(), "Test", vec![OscType::Float(1.)]);
    socket.write_all(body.as_bytes()).unwrap();
    drop(socket);
    await_bulk_and_stop(&state, [worker]);
    let s = state.lock().unwrap();
    let avatar = s.inputs.osc.active_avatar();
    assert_eq!(avatar.params["Test"], 1.);
    assert_eq!(avatar.params["Other"], 0.75);
}

#[test]
fn an_unresponsive_query_times_out_after_five_seconds() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let start = Instant::now();
    let error = query(&query_agent(), &address, "").unwrap_err();
    assert!(matches!(
        error.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::Timeout(_))
    ));
    assert!(start.elapsed() >= Duration::from_millis(4900));
    assert!(start.elapsed() < Duration::from_secs(8));
}

fn start_bulk(server: &TcpListener) -> (Shared, thread::JoinHandle<()>) {
    let host = server.local_addr().unwrap().to_string();
    let state = query_state(vec![host.clone()]);
    state
        .lock()
        .unwrap()
        .inputs
        .osc
        .select(&host, "127.0.0.1:9000".parse().unwrap());
    let shared = state.clone();
    let worker = thread::spawn(move || parameters(shared));
    (state, worker)
}

fn assert_query_closed(mut socket: TcpStream) {
    use std::io::ErrorKind;

    match socket.read(&mut [0]) {
        Ok(0) => {}
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
            ) => {}
        other => panic!("expected the pending request to be cancelled, got {other:?}"),
    }
}

#[test]
fn avatar_and_host_changes_interrupt_stalled_queries() {
    let first = TcpListener::bind("127.0.0.1:0").unwrap();
    let (state, worker) = start_bulk(&first);
    let stalled = accept_query(&first);
    state.lock().unwrap().inputs.osc.avatar_changed();
    assert_query_closed(stalled);
    let mut partial = accept_query(&first);
    partial
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 30\r\n\r\n{")
        .unwrap();
    let second = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = second.local_addr().unwrap().to_string();
    {
        let mut s = state.lock().unwrap();
        s.inputs
            .osc
            .select(&host, "127.0.0.1:9000".parse().unwrap());
        s.inputs.osc.received_packet();
    }
    assert_query_closed(partial);
    serve(
        second,
        [json!({"FULL_PATH":"/avatar/parameters/New","VALUE":[true]})],
    );
    await_bulk_and_stop(&state, [worker]);
    let s = state.lock().unwrap();
    assert_eq!(s.inputs.osc.active_avatar().params["New"], true);
    assert!(!s.logs.iter().any(|line| line.contains("retrying")));
}

#[test]
fn shutdown_interrupts_both_host_discovery_and_bulk() {
    use crate::plugins::Plugin;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (state, bulk) = start_bulk(&listener);
    let first = accept_query(&listener);
    let shared = state.clone();
    let discovery = thread::spawn(move || discover(shared));
    let second = accept_query(&listener);
    {
        let mut s = state.lock().unwrap();
        s.quit = true;
        super::Vrchat.cancel_io(&mut s);
    }
    assert_query_closed(first);
    assert_query_closed(second);
    bulk.join().unwrap();
    discovery.join().unwrap();
    assert!(!state.lock().unwrap().inputs.osc.bulk);
}

#[test]
fn avatar_reload_retries_bulk_without_a_successful_host_probe() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = server.local_addr().unwrap().to_string();
    let state = query_state(vec![host.clone()]);
    {
        let mut s = state.lock().unwrap();
        let osc = &mut s.inputs.osc;
        osc.select(&host, "127.0.0.1:9000".parse().unwrap());
        osc.bulk = true;
        osc.query = QueryStatus::Failed;
    }
    let shared = state.clone();
    let worker = thread::spawn(move || parameters(shared));
    let start = Instant::now();
    state.lock().unwrap().inputs.osc.avatar_changed();
    serve(
        server,
        [
            V::Null,
            json!({"CONTENTS":{"a":{"FULL_PATH":"/avatar/parameters/Second","VALUE":[42]}}}),
        ],
    );
    await_bulk_and_stop(&state, [worker]);
    assert!(start.elapsed() >= Duration::from_millis(500));
    let s = state.lock().unwrap();
    assert_eq!(s.inputs.osc.query, QueryStatus::Failed);
    assert_eq!(s.inputs.osc.avatar.params["Second"], 42);
}

#[test]
fn rediscovery_and_avatar_packets_can_arrive_in_either_order() {
    let target = "127.0.0.1:9000".parse().unwrap();
    let old = "127.0.0.1:35000";
    let new = "127.0.0.1:35001";
    for discovered_first in [true, false] {
        for forget_old in [true, false] {
            let mut state = Runtime::default();
            let osc = &mut state.inputs.osc;
            osc.ports = Some((33776, 33776));
            osc.select(old, target);
            osc.received_packet();
            assert!(osc.merge(osc.generation, vec![("Old".into(), json!(0.9))]));
            osc.query = QueryStatus::Failed;
            osc.last_packet = Some(Instant::now() - Duration::from_secs(30));
            let discover = |osc: &mut OscSession| {
                if forget_old {
                    osc.forget_host(old);
                    assert!(osc.parameter_request().is_none());
                }
                assert!(osc.select(new, target));
            };
            if discovered_first {
                discover(osc);
            }
            let previous = osc.generation;
            for (addr, args) in [
                ("/avatar/change", vec![]),
                ("/avatar/parameters/New", vec![OscType::Double(0.7)]),
            ] {
                receive(
                    &mut state,
                    OscPacket::Message(OscMessage {
                        addr: addr.into(),
                        args,
                    }),
                );
            }
            let osc = &mut state.inputs.osc;
            if !discovered_first {
                let (_, abandoned) = osc.parameter_request().unwrap();
                discover(osc);
                assert!(!osc.merge(abandoned, vec![("Old".into(), json!(1))]));
            }
            assert!(!osc.merge(previous, vec![]));
            assert_eq!(osc.status(), OscStatus::Connected);
            let (host, generation) = osc.parameter_request().unwrap();
            assert_eq!(host, new);
            assert!(osc.merge(
                generation,
                vec![("New".into(), json!(0.1)), ("Other".into(), json!(42))],
            ));
            assert!(osc.active());
            assert_eq!(osc.avatar.params["New"], 0.7);
            assert_eq!(osc.avatar.params["Other"], 42);
            assert!(!osc.avatar.params.contains_key("Old"));
        }
    }
}

#[test]
fn expired_or_completed_avatar_does_not_transfer_to_another_host() {
    let target = "127.0.0.1:9000".parse().unwrap();
    for completed in [true, false] {
        let mut osc = OscSession::default();
        osc.select("old", target);
        osc.received_packet();
        osc.avatar_changed();
        osc.avatar.set("Old", json!(1));
        if completed {
            assert!(osc.merge(osc.generation, vec![]));
        } else {
            osc.last_packet = Some(Instant::now() - Duration::from_secs(30));
        }
        osc.select("new", target);
        assert!(osc.avatar.params.is_empty());
        assert!(osc.parameter_request().is_none());
        assert!(!osc.active());
    }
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
    let client = query_workers(&state);
    let host = json!({"NAME":"VRChat-Client-Test","OSC_IP":"127.0.0.1","OSC_PORT":9000});
    let value = |index: u32| json!({"CONTENTS":{"a":{"FULL_PATH":"/avatar/parameters/Test","VALUE":[index]}}});
    // Stop advertising a valid host after the first bulk response.
    serve(first, [host.clone(), value(0), json!({})]);
    serve(second.try_clone().unwrap(), [host]);
    let start = Instant::now();
    loop {
        let mut s = state.lock().unwrap();
        let osc = &mut s.inputs.osc;
        if osc
            .endpoint
            .as_ref()
            .is_some_and(|(host, _)| host == &hosts[1])
        {
            assert!(osc.parameter_request().is_none());
            assert!(!osc.active());
            osc.received_packet();
            break;
        }
        drop(s);
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(5));
    }
    serve(second, [value(1)]);
    await_bulk_and_stop(&state, client);
    let s = state.lock().unwrap();
    assert_eq!(s.inputs.osc.endpoint.as_ref().unwrap().0, hosts[1]);
    assert_eq!(s.inputs.osc.avatar.params["Test"], 1);
    assert!(s.inputs.osc.active());
}

#[test]
fn local_oscquery_aliases_load_parameters_and_keep_feedback_on_loopback() {
    for address in ["127.0.0.1", "localhost"] {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = server.local_addr().unwrap().to_string();
        let state = query_state(vec![host.clone()]);
        let workers = query_workers(&state);
        serve(
            server,
            [
                json!({"NAME":"VRChat-Client-Test","OSC_IP":address,"OSC_PORT":9000}),
                json!({"CONTENTS":{"a":{"FULL_PATH":"/avatar/parameters/Test","VALUE":[1]}}}),
            ],
        );
        await_bulk_and_stop(&state, workers);
        let s = state.lock().unwrap();
        let osc = &s.inputs.osc;
        assert_eq!(osc.endpoint.as_ref().unwrap().0, host);
        assert_eq!(osc.active_avatar().params["Test"], 1);
        assert_eq!(
            osc.feedback_target(&Default::default()),
            Some("127.0.0.1:9000".parse().unwrap())
        );
    }
}

#[test]
fn unrelated_query_service_and_failed_scan_are_distinct_from_http_failure() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = server.local_addr().unwrap().to_string();
    let state = query_state(vec![host.clone()]);
    let old_generation = {
        let mut s = state.lock().unwrap();
        s.inputs
            .osc
            .select(&host, "127.0.0.1:9000".parse().unwrap());
        s.inputs.osc.generation
    };
    let shared = state.clone();
    let client = thread::spawn(move || discover(shared));
    serve(
        server,
        [json!({"NAME":"Other","OSC_IP":"127.0.0.1","OSC_PORT":9000})],
    );
    let wait = |status| {
        for _ in 0..200 {
            if state.lock().unwrap().inputs.osc.query == status {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(state.lock().unwrap().inputs.osc.query, status);
    };
    wait(QueryStatus::NotFound);
    {
        let mut s = state.lock().unwrap();
        assert!(s.inputs.osc.endpoint.is_none());
        assert!(!s.inputs.osc.merge(old_generation, vec![]));
        s.inputs.osc.candidates.clear();
    }
    wait(QueryStatus::Searching);
    state.lock().unwrap().inputs.osc.scan_failed = true;
    wait(QueryStatus::ScanFailed);
    state.lock().unwrap().quit = true;
    client.thread().unpark();
    client.join().unwrap();
}

#[test]
fn feedback_delivers_each_tick_and_discards_obsolete_samples() {
    use crate::plugins::intiface::{Intiface, devices::devices};
    use crate::runtime::Settings;

    let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
    receiver
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let state = query_state(vec![]);
    let mut link = crate::plugins::links::new_link("vrchat.avatarParameter");
    link["parameter"] = json!("D");
    let mut raw = crate::tests::configured(link);
    raw["plugins"]["vrchat"]["maxLevelParam"] = json!("Meter");
    {
        let mut s = state.lock().unwrap();
        s.set_config(Some(Arc::new(Settings::new(&raw))));
        let fixture = crate::tests::fixture(json!({"Vibrate":{"Value":[0,100]}}));
        let devices = devices(&fixture, &s.config).unwrap();
        Intiface::replace_devices(&mut s, "test", devices);
        s.inputs.osc.select("local", receiver.local_addr().unwrap());
        s.inputs.osc.bulk = true;
    }
    let tick = |value: f64| {
        let mut s = state.lock().unwrap();
        s.inputs.osc.avatar.set("D", json!(value));
        Intiface::tick(&mut s);
        assert_eq!(s.max_level(), value);
    };
    let feedback = |expected: &[f32]| {
        send_feedback(&sender, &state, &Default::default(), false);
        for &value in expected {
            let mut buf = [0; 2048];
            let len = receiver.recv(&mut buf).unwrap();
            let (_, packet) = rosc::decoder::decode_udp(&buf[..len]).unwrap();
            assert_eq!(
                packet,
                OscPacket::Message(OscMessage {
                    addr: "/avatar/parameters/Meter".into(),
                    args: vec![OscType::Float(value)],
                })
            );
        }
    };

    tick(0.);
    feedback(&[0.]);
    // The next receive loop runs after the pulse is already over.
    tick(1.);
    tick(0.);
    feedback(&[1., 0.]);
    for value in [1., 1., 0., 1., 0., 0.] {
        tick(value);
    }
    feedback(&[0., 1., 0., 0.]);
    tick(1.);
    tick(0.);
    state.lock().unwrap().inputs.osc.avatar_changed();
    feedback(&[0.]);
    state.lock().unwrap().inputs.osc.bulk = true;
    tick(1.);
    Intiface::disconnect(&mut state.lock().unwrap());
    feedback(&[0.]);
    feedback(&[0.]);
    receiver.set_nonblocking(true).unwrap();
    assert_eq!(
        receiver.recv(&mut [0; 2048]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn feedback_survives_failed_query_only_for_a_live_local_session() {
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    udp.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let target = udp.local_addr().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = server.local_addr().unwrap().to_string();
    let state = query_state(vec![host.clone()]);
    {
        let mut s = state.lock().unwrap();
        let config = Arc::get_mut(&mut s.config).unwrap();
        config.plugins.vrchat.max_level_param = "Test/Max".into();
    }
    let worker = query_workers(&state);
    serve(
        server,
        [
            json!({"NAME":"VRChat-Client-Test","OSC_IP":"127.0.0.1","OSC_PORT":target.port()}),
            json!({"CONTENTS":{
                "a":{"FULL_PATH":"/avatar/parameters/OGB/Enabled","VALUE":[false]},
                "b":{"FULL_PATH":"/avatar/parameters/OGB_ENABLED","VALUE":[false]}
            }}),
            V::Null,
        ],
    );
    let local = Default::default();
    for _ in 0..200 {
        if state.lock().unwrap().inputs.osc.query == QueryStatus::Failed {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state.lock().unwrap().inputs.osc.query, QueryStatus::Failed);
    state.lock().unwrap().inputs.osc.received_packet();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    send_feedback(&sender, &state, &local, true);
    await_bulk_and_stop(&state, worker);
    let mut received = Runtime::default();
    for _ in 0..3 {
        let mut buf = [0; 2048];
        let len = udp.recv(&mut buf).unwrap();
        receive(
            &mut received,
            rosc::decoder::decode_udp(&buf[..len]).unwrap().1,
        );
    }
    let params = &received.inputs.osc.avatar.params;
    assert_eq!(params["Test/Max"], 0.0);
    assert_eq!(params["OGB/Enabled"], true);
    assert_eq!(params["OGB_ENABLED"], true);

    // Stopping the workers also requests shutdown. A live session should
    // no longer emit feedback once shutdown has begun.
    send_feedback(&sender, &state, &local, true);
    udp.set_nonblocking(true).unwrap();
    assert_eq!(
        udp.recv(&mut [0; 2048]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );

    let mut s = state.lock().unwrap();
    let osc = &mut s.inputs.osc;
    osc.last_packet = Some(Instant::now() - Duration::from_secs(16));
    assert_eq!(osc.feedback_target(&local), None);
    osc.received_packet();
    assert_eq!(osc.feedback_target(&local), None);
    osc.select(&host, target);
    assert_eq!(osc.feedback_target(&local), Some(target));
    osc.avatar_changed();
    osc.query = QueryStatus::Failed;
    assert_eq!(osc.feedback_target(&local), None);
    let replacement = "192.0.2.5:9000".parse().unwrap();
    osc.select(&host, replacement);
    assert_eq!(osc.feedback_target(&local), None);
}

#[test]
fn reconnect_keeps_live_values_and_new_sessions_reject_delayed_replies() {
    let mut osc = OscSession::default();
    osc.avatar_changed();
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
    osc.avatar_changed();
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
    state.inputs.osc.avatar_changed();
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
    state.inputs.osc.avatar_changed();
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
fn legacy_contacts_keep_independent_motion_and_reset_between_avatars() {
    use super::config::{SOCKET, TOUCH};
    use crate::{
        plugins::links::new_link,
        routing::{Route, Router},
    };
    let mut state = Runtime::default();
    let mut socket = new_link(SOCKET);
    socket["plugs"]["mode"] = json!("movement");
    let route = Route::new(&json!([new_link(TOUCH), socket]));
    let mut router = Router::default();
    let mut levels = Vec::new();
    let mut tick = |s: &Runtime| router.route(&route, &s.inputs, 100., false, &mut levels);
    let osc = &mut state.inputs.osc;
    osc.received_packet();
    osc.bulk = true;
    let tps = "TPS_Internal/Orf/A/Depth_In";
    let vfh = "VFH/Zone/Touch/A/Others";
    let ogb = "OGB/Touch/A/Others";
    osc.avatar.set(tps, json!(0.25));
    assert_eq!(tick(&state), (0., false));
    state.inputs.osc.avatar.set(tps, json!(0.5));
    assert_eq!(tick(&state), (0.5, false));
    // Native zones supersede TPS. Equal display names from different formats
    // must not share a derivative, even across back-to-back active frames.
    state.inputs.osc.avatar.set(vfh, json!(0.125));
    state.inputs.osc.avatar.set(ogb, json!(0.875));
    state.inputs.osc.avatar.set(tps, json!(1.));
    assert_eq!(tick(&state), (0., false));
    state.inputs.osc.avatar.set(vfh, json!(0.375));
    assert_eq!(tick(&state), (0.5, false));
    assert_eq!(tick(&state), (0., false));
    state.inputs.osc.avatar_changed();
    state.inputs.osc.bulk = true;
    state.inputs.osc.avatar.set(vfh, json!(0.875));
    assert_eq!(tick(&state), (0., false));
    state.inputs.osc.avatar.set(vfh, json!(0.75));
    assert_eq!(tick(&state), (0.25, true));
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
