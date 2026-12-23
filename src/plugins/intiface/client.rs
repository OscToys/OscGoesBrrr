use super::{config::Connection, devices, discovery::connection_urls};
use crate::runtime::Shared;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, stream::MaybeTlsStream};

struct Session {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    id: u32,
}
impl Session {
    fn connect(uri: &str) -> Result<Self> {
        let url = url::Url::parse(uri)?;
        let host = url
            .host_str()
            .context("Missing host")?
            .trim_matches(['[', ']']);
        let port = url.port_or_known_default().context("Missing port")?;
        let socket = (host, port)
            .to_socket_addrs()?
            .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).ok())
            .context("Connection failed")?;
        socket.set_nodelay(true)?;
        socket.set_write_timeout(Some(Duration::from_secs(1)))?;
        socket.set_read_timeout(Some(Duration::from_secs(3)))?;
        let (ws, _) = tungstenite::client_tls(uri, socket)?;
        let tcp = match ws.get_ref() {
            MaybeTlsStream::Plain(s) => s,
            MaybeTlsStream::NativeTls(s) => s.get_ref(),
            _ => bail!("Unsupported socket"),
        };
        tcp.set_read_timeout(Some(Duration::from_millis(8)))?;
        Ok(Self { ws, id: 0 })
    }
    fn send(&mut self, kind: &str, mut args: V) -> Result<u32> {
        self.id = self.id % 1_000_000_000 + 1;
        args["Id"] = json!(self.id);
        self.ws
            .send(Message::Text(json!([{(kind):args}]).to_string().into()))?;
        Ok(self.id)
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
        let mut request = None;
        let mut ready = false;
        let mut scan = start + Duration::from_secs(1);
        let mut scanning = false;
        let mut next = start;
        loop {
            let commands = {
                let mut s = state.lock().unwrap();
                if s.quit || &s.config.plugins.intiface != settings {
                    let stops = s
                        .outputs
                        .intiface
                        .devices
                        .iter()
                        .filter_map(|d| d.stop())
                        .collect::<Vec<_>>();
                    drop(s);
                    for stop in stops {
                        self.send("OutputCmd", stop)?;
                    }
                    self.ws.close(None)?;
                    return Ok(());
                }
                if ready && Instant::now() >= next {
                    let interval = Duration::from_secs_f64(1. / 15.);
                    next += interval;
                    if next < Instant::now() {
                        next = Instant::now() + interval
                    }
                    super::Intiface::tick(&mut s)
                } else {
                    vec![]
                }
            };
            for cmd in commands {
                self.send("OutputCmd", cmd)?;
            }
            if ready && Instant::now() >= scan {
                self.send(
                    if scanning {
                        "StopScanning"
                    } else {
                        "StartScanning"
                    },
                    json!({}),
                )?;
                scanning = !scanning;
                scan = Instant::now() + Duration::from_secs(if scanning { 10 } else { 1 });
            }
            ensure!(
                ready || start.elapsed() < Duration::from_secs(3),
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
                if kind == "Error" {
                    if !ready {
                        bail!("Handshake failed: {}", p["ErrorMessage"])
                    }
                    state
                        .lock()
                        .unwrap()
                        .log(format!("Intiface {}", p["ErrorMessage"]));
                } else if !ready && id == hello && request.is_none() && kind == "ServerInfo" {
                    request = Some(self.send("RequestDeviceList", json!({}))?);
                } else if kind == "DeviceList" && (ready || request == Some(id)) {
                    let settings = state.lock().unwrap().config.clone();
                    match devices::devices(&p["Devices"], &settings) {
                        Ok(devices) => {
                            ready = true;
                            let mut s = state.lock().unwrap();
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

pub fn run(state: Shared) {
    loop {
        let (settings, servers) = {
            let s = state.lock().unwrap();
            if s.quit {
                return;
            }
            (
                s.config.plugins.intiface.clone(),
                s.outputs.intiface.servers.clone(),
            )
        };
        for uri in connection_urls(&settings, servers) {
            let result =
                Session::connect(&uri).and_then(|mut session| session.run(&state, &uri, &settings));
            let mut s = state.lock().unwrap();
            let connected = s.outputs.intiface.disconnect();
            if let Err(e) = result {
                s.log(format!("Intiface {uri}: {e}"))
            }
            if connected || s.quit || s.config.plugins.intiface != settings {
                break;
            }
        }
        for _ in 0..20 {
            thread::park_timeout(Duration::from_millis(50));
            let s = state.lock().unwrap();
            if s.quit {
                return;
            }
            if s.config.plugins.intiface != settings {
                break;
            }
        }
    }
}
