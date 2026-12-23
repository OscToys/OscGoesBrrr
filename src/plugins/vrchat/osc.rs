use super::{
    oscquery::{announce, http, local_ips},
    proxy,
};
use crate::runtime::{Runtime, Shared};
use anyhow::{Context, Result, bail};
use rosc::{OscMessage, OscPacket, OscType};
use serde_json::json;
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket},
    thread,
    time::{Duration, Instant},
};

pub(super) const PREFIX: &str = "/avatar/parameters/";
pub(super) fn receive(s: &mut Runtime, packet: OscPacket) {
    match packet {
        OscPacket::Bundle(b) => {
            for p in b.content {
                receive(s, p)
            }
        }
        OscPacket::Message(m) if m.addr == "/avatar/change" => {
            s.inputs.osc.reset();
            s.log("Avatar changed");
        }
        OscPacket::Message(m) => {
            let Some(key) = m.addr.strip_prefix(PREFIX) else {
                return;
            };
            let v = match m.args.first() {
                Some(OscType::Float(n)) => json!(*n as f64),
                Some(OscType::Double(n)) => json!(n),
                Some(OscType::Int(n)) => json!(n),
                Some(OscType::Bool(n)) => json!(n),
                Some(OscType::String(n)) => json!(n),
                _ => return,
            };
            s.inputs.osc.avatar.set(key, v);
        }
    }
}
pub(super) fn send(sock: &UdpSocket, to: SocketAddr, key: &str, value: OscType) {
    let msg = OscPacket::Message(OscMessage {
        addr: format!("{PREFIX}{key}"),
        args: vec![value],
    });
    if let Ok(buf) = rosc::encoder::encode(&msg) {
        let _ = sock.send_to(&buf, to);
    }
}
fn listen(state: &Shared, auto: bool) -> Result<()> {
    let fixed = if auto {
        None
    } else {
        Some(UdpSocket::bind("0.0.0.0:9001").context("Cannot bind OSC port 9001")?)
    };
    let (listener, socket, port) = (33776..=65535)
        .find_map(|p| {
            let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, p)).ok()?;
            let port = if auto { p } else { 9001 };
            let udp = if let Some(s) = &fixed {
                s.try_clone().ok()?
            } else {
                UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).ok()?
            };
            Some((tcp, udp, port))
        })
        .context("Cannot bind OSC port")?;
    listener.set_nonblocking(true)?;
    {
        let mut s = state.lock().unwrap();
        s.inputs.osc.ports = Some((port, listener.local_addr()?.port()));
        s.inputs.osc.error = None;
    }
    socket.set_read_timeout(Some(Duration::from_millis(12)))?;
    let proxy = UdpSocket::bind("0.0.0.0:0")?;
    let mut ips = local_ips();
    let mut buf = [0; 65536];

    let mut broadcast = Instant::now();
    let mut feedback = broadcast;
    let mut targets = proxy::ProxyTargets::default();
    state
        .lock()
        .unwrap()
        .log(format!("OSC listening on UDP {port}"));
    loop {
        let config = {
            let s = state.lock().unwrap();
            if s.quit || auto != s.config.plugins.vrchat.use_osc_query {
                return Ok(());
            }
            s.config.clone()
        };
        let settings = &config.plugins.vrchat;
        targets.update(&settings.osc_proxy);
        if let Ok((stream, _)) = listener.accept() {
            thread::spawn(move || {
                let _ = http(stream, port);
            });
        }
        match socket.recv_from(&mut buf) {
            Ok((len, SocketAddr::V4(from)))
                if ips.contains(from.ip()) || from.ip().is_loopback() =>
            {
                for addr in targets.destinations(port, &ips) {
                    let _ = proxy.send_to(&buf[..len], addr);
                }
                if let Ok((_, packet)) = rosc::decoder::decode_udp(&buf[..len]) {
                    let mut s = state.lock().unwrap();
                    s.inputs.osc.received_packet();
                    receive(&mut s, packet);
                }
            }
            Err(e)
                if !matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                bail!("{e}")
            }
            _ => (),
        }
        let now = Instant::now();
        if now >= broadcast {
            ips = local_ips();
            if auto {
                for ip in ips.iter().filter(|ip| !ip.is_loopback()) {
                    if let Err(e) = announce(*ip, port) {
                        state.lock().unwrap().log(format!("mDNS: {e}"))
                    }
                }
            }
        }
        if now >= feedback || now >= broadcast {
            let s = state.lock().unwrap();
            if let Some(&(_, to)) = s.inputs.osc.connected_endpoint() {
                let level = s.max_level() as f32;
                let enabled = ["OGB/Enabled", "OGB_ENABLED"];
                let flags = enabled.map(|key| {
                    now >= broadcast
                        && s.inputs.osc.active()
                        && s.inputs.osc.avatar.params.contains_key(key)
                });
                drop(s);
                let max = &settings.max_level_param;
                if !max.is_empty() {
                    send(&socket, to, max, OscType::Float(level))
                }
                for (key, present) in enabled.into_iter().zip(flags) {
                    if present {
                        send(&socket, to, key, OscType::Bool(true))
                    }
                }
            }
            feedback = now + Duration::from_millis(66);
            if now >= broadcast {
                broadcast = now + Duration::from_secs(5)
            }
        }
    }
}
pub fn run(state: Shared) {
    loop {
        let auto = {
            let s = state.lock().unwrap();
            if s.quit {
                break;
            }
            s.config.plugins.vrchat.use_osc_query
        };
        let result = listen(&state, auto);
        let mut s = state.lock().unwrap();
        s.inputs.osc.reset();
        s.inputs.osc.last_packet = None;
        s.inputs.osc.ports = None;
        if let Err(e) = result {
            s.inputs.osc.error = Some(e.to_string());
            s.log(format!("OSC: {e}"));
            drop(s);
            thread::park_timeout(Duration::from_secs(2));
        }
    }
}
