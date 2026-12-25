//! Loopback Intiface server helpers for the session and desktop tests.
use serde_json::{Value as V, json};
use std::{
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn accept(listener: &TcpListener, timeout: Duration) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let start = Instant::now();
    let socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(start.elapsed() < timeout, "timed out waiting for Intiface");
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("accept failed: {e}"),
        }
    };
    socket.set_nonblocking(false).unwrap();
    socket.set_read_timeout(Some(timeout)).unwrap();
    socket
}

pub(crate) fn read(ws: &mut tungstenite::WebSocket<TcpStream>) -> V {
    serde_json::from_slice(&ws.read().unwrap().into_data()).unwrap()
}

pub(crate) fn device_session(
    server: &TcpListener,
    devices: &V,
) -> tungstenite::WebSocket<TcpStream> {
    let mut ws = tungstenite::accept(accept(server, Duration::from_secs(3))).unwrap();
    assert_eq!(read(&mut ws)[0]["RequestServerInfo"]["Id"], 1);
    ws.send(json!([{"ServerInfo":{"Id":1}}]).to_string().into())
        .unwrap();
    assert_eq!(read(&mut ws)[0]["RequestDeviceList"]["Id"], 2);
    let packet = json!([{"DeviceList":{"Id":2,"Devices":devices}}]);
    ws.send(packet.to_string().into()).unwrap();
    ws
}

pub(crate) fn vibration_session(
    server: &TcpListener,
    expected: u32,
) -> tungstenite::WebSocket<TcpStream> {
    let devices = super::fixture(json!({"Vibrate":{"Value":[0,100]}}));
    let mut ws = device_session(server, &devices);
    assert_eq!(
        read(&mut ws)[0]["OutputCmd"]["Command"]["Vibrate"]["Value"],
        expected
    );
    ws
}
