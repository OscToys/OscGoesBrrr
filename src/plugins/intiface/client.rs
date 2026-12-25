use super::{config::Connection, devices, discovery::connection_urls, scan::Scanner, transport};
use crate::runtime::{Runtime, Shared};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    io::ErrorKind,
    thread,
    time::{Duration, Instant},
};
use tungstenite::Message;

fn current(state: &Runtime, settings: &Connection) -> bool {
    state.outputs_enabled() && &state.config.plugins.intiface == settings
}

// Both schedules start with the first valid device list. Subsequent device
// notifications must not restart either timer.
struct ActiveSession {
    next_output: Instant,
    scanner: Scanner,
}

impl ActiveSession {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            next_output: now,
            scanner: Scanner::new(now),
        }
    }

    fn output_due(&mut self, now: Instant) -> bool {
        if now < self.next_output {
            return false;
        }
        let interval = Duration::from_secs_f64(1. / 15.);
        self.next_output += interval;
        if self.next_output < now {
            self.next_output = now + interval;
        }
        true
    }
}

enum Phase {
    ServerInfo(u32),
    DeviceList(u32),
    Active(ActiveSession),
}

impl Phase {
    fn pending(&self, id: u32) -> Option<&'static str> {
        match self {
            Self::ServerInfo(expected) if *expected == id => Some("RequestServerInfo"),
            Self::DeviceList(expected) if *expected == id => Some("RequestDeviceList"),
            _ => None,
        }
    }
}

struct Session {
    ws: transport::Socket,
    id: u32,
}
impl Session {
    fn send(&mut self, kind: &str, mut args: V) -> Result<u32> {
        self.id = self.id % 1_000_000_000 + 1;
        args["Id"] = json!(self.id);
        self.ws
            .send(Message::Text(json!([{(kind):args}]).to_string().into()))
            .with_context(|| format!("Could not send {kind} request {}", self.id))?;
        Ok(self.id)
    }
    fn output(&mut self, state: &Shared, command: V) -> Result<()> {
        self.send("OutputCmd", command)?;
        state.lock().unwrap().traffic.commands += 1;
        Ok(())
    }

    fn run(&mut self, state: &Shared, uri: &str, settings: &Connection) -> Result<()> {
        let hello = self.send(
            "RequestServerInfo",
            json!({
                "ClientName":"OscGoesBrrr",
                "ProtocolVersionMajor":4,
                "ProtocolVersionMinor":0
            }),
        )?;
        let start = Instant::now();
        let mut phase = Phase::ServerInfo(hello);
        loop {
            let commands = {
                let mut s = state.lock().unwrap();
                if !current(&s, settings) {
                    let stops = s
                        .outputs
                        .intiface
                        .devices
                        .iter()
                        .filter_map(|d| d.stop())
                        .collect::<Vec<_>>();
                    drop(s);
                    for stop in stops {
                        self.output(state, stop)?;
                    }
                    self.ws.close(None)?;
                    return Ok(());
                }
                if let Phase::Active(session) = &mut phase
                    && session.output_due(Instant::now())
                {
                    super::Intiface::tick(&mut s)
                } else {
                    vec![]
                }
            };
            for cmd in commands {
                self.output(state, cmd)?;
            }
            if let Phase::Active(session) = &mut phase
                && let Some(id) = session
                    .scanner
                    .tick(Instant::now(), |kind| self.send(kind, json!({})))?
            {
                state
                    .lock()
                    .unwrap()
                    .log(format!("Intiface scan request {id} at {uri} timed out"));
            }
            ensure!(
                matches!(phase, Phase::Active(_)) || start.elapsed() < Duration::from_secs(3),
                "Handshake timed out"
            );
            let msg = match self.ws.read() {
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue;
                }
                Ok(Message::Close(_)) => bail!("Socket closed"),
                Ok(m) if m.is_text() || m.is_binary() => m,
                Ok(_) => continue,
                Err(e) => return Err(e.into()),
            };
            let Ok(packet) =
                serde_json::from_slice::<Vec<serde_json::Map<String, V>>>(&msg.into_data())
            else {
                state.lock().unwrap().log("Invalid Intiface packet");
                continue;
            };
            for (kind, p) in packet.into_iter().flatten() {
                let Some(id) = p["Id"].as_u64().and_then(|n| u32::try_from(n).ok()) else {
                    continue;
                };
                if let Phase::Active(session) = &mut phase
                    && matches!(kind.as_str(), "Ok" | "Error")
                {
                    session.scanner.reply(id, kind == "Ok", Instant::now());
                }
                if kind == "Error" {
                    if let Some(operation) = phase.pending(id) {
                        bail!("{operation} request {id} failed: {}", p["ErrorMessage"])
                    }
                    state.lock().unwrap().log(format!(
                        "Intiface request {id} at {uri}: {}",
                        p["ErrorMessage"]
                    ));
                } else if kind == "ServerInfo"
                    && matches!(phase, Phase::ServerInfo(expected) if id == expected)
                {
                    phase = Phase::DeviceList(self.send("RequestDeviceList", json!({}))?);
                } else if kind == "DeviceList"
                    && (matches!(phase, Phase::Active(_))
                        || matches!(phase, Phase::DeviceList(expected) if id == expected))
                {
                    let config = state.lock().unwrap().config.clone();
                    match devices::devices(&p["Devices"], &config) {
                        Ok(devices) => {
                            let mut s = state.lock().unwrap();
                            if !current(&s, settings) {
                                continue;
                            }
                            if matches!(phase, Phase::DeviceList(_)) {
                                phase = Phase::Active(ActiveSession::new());
                            }
                            if super::Intiface::replace_devices(&mut s, uri, devices) {
                                s.log(format!("Intiface connected to {uri}"));
                            }
                        }
                        Err(e) => state
                            .lock()
                            .unwrap()
                            .log(format!("Invalid device list: {e}")),
                    }
                }
            }
        }
    }
}

fn try_server(state: &Shared, uri: &str, settings: &Connection) -> Result<()> {
    let cancelled = || !current(&state.lock().unwrap(), settings);
    if let Some(ws) = transport::connect(uri, cancelled)?
        && !cancelled()
    {
        Session { ws, id: 0 }.run(state, uri, settings)?;
    }
    Ok(())
}

pub fn run(state: Shared) {
    loop {
        let (settings, servers) = {
            let s = state.lock().unwrap();
            if s.quit {
                return;
            }
            // Wait for valid settings before selecting a server. This also
            // covers startup when there is no previous valid configuration.
            if !s.outputs_enabled() {
                drop(s);
                thread::park_timeout(Duration::from_millis(100));
                continue;
            }
            (
                s.config.plugins.intiface.clone(),
                s.outputs.intiface.servers.clone(),
            )
        };
        for uri in connection_urls(&settings, servers) {
            let result = try_server(&state, &uri, &settings);
            let mut s = state.lock().unwrap();
            let connected = super::Intiface::disconnect(&mut s);
            if !current(&s, &settings) {
                break;
            }
            if let Err(e) = result {
                s.log(format!("Intiface {uri}: {e:#}"))
            }
            if connected {
                break;
            }
        }
        for _ in 0..20 {
            if !current(&state.lock().unwrap(), &settings) {
                break;
            }
            thread::park_timeout(Duration::from_millis(50));
        }
    }
}
