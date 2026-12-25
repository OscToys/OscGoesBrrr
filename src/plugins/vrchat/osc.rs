use super::{
    oscquery::{announce, http, local_ips},
    proxy,
};
use crate::runtime::{Runtime, Shared};
use anyhow::{Context, Result, bail};
use rosc::{OscMessage, OscPacket, OscType};
use serde_json::json;
use std::{
    collections::HashSet,
    net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket},
    thread,
    time::{Duration, Instant},
};

pub(super) const PREFIX: &str = "/avatar/parameters/";

// Every explicit OSC argument replaces the previous reading. Preserve long
// integers as display text: the bridge treats them as non-scalar values.
fn parameter_value(value: OscType) -> serde_json::Value {
    use serde_json::Value;
    match value {
        OscType::Float(n) => json!(n as f64),
        OscType::Double(n) => json!(n),
        OscType::Int(n) => json!(n),
        OscType::Bool(b) => Value::Bool(b),
        OscType::String(s) => Value::String(s),
        OscType::Char(c) => Value::String(c.to_string()),
        OscType::Long(n) => Value::String(n.to_string()),
        OscType::Inf => json!(1),
        OscType::Nil
        | OscType::Array(_)
        | OscType::Time(_)
        | OscType::Blob(_)
        | OscType::Color(_)
        | OscType::Midi(_) => Value::Null,
    }
}

pub(super) fn receive(s: &mut Runtime, packet: OscPacket) {
    let message = match packet {
        OscPacket::Message(m) => m,
        OscPacket::Bundle(bundle) => {
            for child in bundle.content {
                receive(s, child);
            }
            return;
        }
    };
    // Bundles are containers. Only messages count as activity, including
    // when nested bundles contain no messages at all.
    s.traffic.osc += 1;
    s.inputs.osc.received_packet();
    if message.addr == "/avatar/change" {
        s.inputs.osc.avatar_changed();
        s.log("Avatar changed");
        return;
    }
    let Some(key) = message.addr.strip_prefix(PREFIX) else {
        return;
    };
    if let Some(arg) = message.args.into_iter().next() {
        s.inputs.osc.avatar.set(key, parameter_value(arg));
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

pub(super) fn send_feedback(
    socket: &UdpSocket,
    state: &Shared,
    ips: &HashSet<Ipv4Addr>,
    broadcast: bool,
) {
    let mut s = state.lock().unwrap();
    let mut levels = std::mem::take(&mut s.inputs.osc.levels);
    if !s.outputs_enabled() {
        return;
    }
    let osc = &s.inputs.osc;
    let Some(to) = osc.feedback_target(ips) else {
        return;
    };
    let config = s.config.clone();
    let max = &config.plugins.vrchat.max_level_param;
    if !max.is_empty() && levels.is_empty() {
        // Keep idle feedback alive, including zero after a disconnect.
        levels.push_back(s.max_level() as f32);
    }
    let enabled = ["OGB/Enabled", "OGB_ENABLED"];
    let flags = enabled.map(|key| broadcast && osc.active() && osc.avatar.params.contains_key(key));
    drop(s);
    if !max.is_empty() {
        for level in levels {
            send(socket, to, max, OscType::Float(level));
        }
    }
    for (key, present) in enabled.into_iter().zip(flags) {
        if present {
            send(socket, to, key, OscType::Bool(true))
        }
    }
}

fn listen(state: &Shared, auto: bool, targets: &mut proxy::ProxyTargets) -> Result<()> {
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
    let mut idle_feedback = broadcast;
    targets.invalidate();
    state
        .lock()
        .unwrap()
        .log(format!("OSC listening on UDP {port}"));
    loop {
        let (config, pending) = {
            let s = state.lock().unwrap();
            if s.quit || auto != s.config.plugins.vrchat.use_osc_query {
                return Ok(());
            }
            (s.config.clone(), !s.inputs.osc.levels.is_empty())
        };
        // Drain ticks before blocking on the socket. Only idle feedback
        // and the much slower enabled flags need their own timers.
        let now = Instant::now();
        if now >= broadcast {
            let current = local_ips();
            if ips != current {
                ips = current;
                targets.invalidate();
            }
            if auto {
                for ip in ips.iter().filter(|ip| !ip.is_loopback()) {
                    if let Err(e) = announce(*ip, port) {
                        state.lock().unwrap().log(format!("mDNS: {e}"))
                    }
                }
            }
        }
        if pending || now >= idle_feedback || now >= broadcast {
            send_feedback(&socket, state, &ips, now >= broadcast);
            idle_feedback = now + Duration::from_millis(100);
            if now >= broadcast {
                broadcast = now + Duration::from_secs(5)
            }
        }
        let settings = &config.plugins.vrchat;
        targets.update(&settings.osc_proxy, state);
        if let Ok((stream, _)) = listener.accept() {
            thread::spawn(move || {
                let _ = http(stream, port);
            });
        }
        let datagram = match socket.recv_from(&mut buf) {
            Ok((len, SocketAddr::V4(from)))
                if ips.contains(from.ip()) || from.ip().is_loopback() =>
            {
                Some(&buf[..len])
            }
            Ok((_, from)) => {
                let mut s = state.lock().unwrap();
                s.traffic.rejected += 1;
                s.traffic.last_rejected = Some(from.ip());
                None
            }
            Err(e)
                if !matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                bail!("{e}")
            }
            _ => None,
        };
        // Drain completed DNS lookups on idle ticks too. A one-off message
        // such as /avatar/change may have no following datagram.
        targets.forward(&proxy, datagram, port, &ips, state);
        if let Some(data) = datagram
            && let Ok((_, packet)) = rosc::decoder::decode_udp(data)
        {
            receive(&mut state.lock().unwrap(), packet);
        }
    }
}
pub fn run(state: Shared) {
    let mut targets = proxy::ProxyTargets::default();
    loop {
        let auto = {
            let s = state.lock().unwrap();
            if s.quit {
                break;
            }
            s.config.plugins.vrchat.use_osc_query
        };
        let result = listen(&state, auto, &mut targets);
        let mut s = state.lock().unwrap();
        s.inputs.osc.end_stream();
        s.inputs.osc.ports = None;
        if let Err(e) = result {
            s.inputs.osc.error = Some(e.to_string());
            s.log(format!("OSC: {e}"));
            drop(s);
            thread::park_timeout(Duration::from_secs(2));
        }
    }
}
