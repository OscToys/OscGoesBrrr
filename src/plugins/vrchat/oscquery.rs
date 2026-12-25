use super::{QueryStatus, osc::PREFIX};
use crate::{
    config::text,
    runtime::{Shared, discovery::interface_ips},
};
use anyhow::Result;
use mdns_sd::ResolvedService;
use serde_json::{Value as V, json};
use std::{
    collections::HashSet,
    io::{BufRead, BufReader, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

pub const SERVICE: &str = "_oscjson._tcp.local.";

pub fn targets(info: &ResolvedService) -> Vec<String> {
    let mut targets = vec![];
    let ips = local_ips();
    let port = info.get_port();
    for addr in info.get_addresses() {
        if let IpAddr::V4(ip) = addr.to_ip_addr()
            && ips.contains(&ip)
        {
            targets.push(format!("127.0.0.1:{port}"));
            targets.push(format!("{ip}:{port}"));
        }
    }
    targets
}

pub(super) fn local_ips() -> HashSet<Ipv4Addr> {
    let mut ips = HashSet::from([Ipv4Addr::LOCALHOST]);
    for ip in interface_ips() {
        if let IpAddr::V4(ip) = ip {
            ips.insert(ip);
        }
    }
    ips
}

pub(super) fn http(mut stream: TcpStream, port: u16) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    use std::io::Read;
    reader.by_ref().take(8192).read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (status, value) = match (words.next(), words.next()) {
        (Some("GET"), Some("/?HOST_INFO")) => (
            "200 OK",
            json!({
                "EXTENSIONS":{"ACCESS":true,"VALUE":true,"RANGE":true,"DESCRIPTION":true,"TAGS":true,"CRITICAL":true,"CLIPMODE":true},
                "OSC_IP":"127.0.0.1","OSC_PORT":port,"OSC_TRANSPORT":"UDP"
            }),
        ),
        (Some("GET"), Some("/")) => (
            "200 OK",
            json!({
                "FULL_PATH":"/","DESCRIPTION":"root node","ACCESS":0,
                "CONTENTS":{"avatar":{"FULL_PATH":"/avatar","ACCESS":0,"CONTENTS":{"change":{"FULL_PATH":"/avatar/change","ACCESS":2}}}}
            }),
        ),
        (Some("GET"), Some(p)) if p.starts_with("/?") => ("400 Bad Request", V::Null),
        (Some("GET"), _) => ("404 Not Found", V::Null),
        _ => ("405 Method Not Allowed", V::Null),
    };
    let body = value.to_string();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    Ok(())
}

// VRChat expects the advertised A record to point at loopback on every interface.
pub(super) fn announcement(port: u16) -> Vec<u8> {
    fn name(s: &str) -> Vec<u8> {
        let mut bytes = vec![];
        for part in s.split('.') {
            bytes.push(part.len() as u8);
            bytes.extend_from_slice(part.as_bytes());
        }
        bytes.push(0);
        bytes
    }
    let service = "_oscjson._tcp.local";
    let instance = "OGB._oscjson._tcp.local";
    let host = "OGB.oscjson.tcp";
    // Older VRChat OSCQuery readers only look for the port and address in
    // additional records. Send one PTR answer, then SRV, TXT and A.
    let mut data = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 3];
    let mut srv = vec![0; 4];
    srv.extend(port.to_be_bytes());
    srv.extend(name(host));
    for (owner, kind, payload) in [
        (service, 12, name(instance)),
        (instance, 33, srv),
        (instance, 16, b"\x09txtvers=1".to_vec()),
        (host, 1, vec![127, 0, 0, 1]),
    ] {
        data.extend(name(owner));
        data.extend([
            0,
            kind,
            if kind == 12 { 0 } else { 128 },
            1,
            0,
            0,
            0,
            120,
            0,
            payload.len() as u8,
        ]);
        data.extend(payload);
    }
    data
}
pub(super) fn announce(ip: Ipv4Addr, port: u16) -> Result<()> {
    use socket2::{Domain, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, None)?;
    s.set_reuse_address(true)?;
    s.bind(&SocketAddr::from((ip, 5353)).into())?;
    s.set_multicast_if_v4(&ip)?;
    s.set_multicast_ttl_v4(255)?;
    s.set_multicast_loop_v4(true)?;
    s.send_to(
        &announcement(port),
        &SocketAddr::from(([224, 0, 0, 251], 5353)).into(),
    )?;
    Ok(())
}

// Discovery outlives individual avatars. Give each avatar its own HTTP
// connection pool so a reset interrupts even a blocked response body.
#[derive(Default)]
pub(super) struct Queries {
    discovery: Option<ureq::Agent>,
    parameters: Option<ureq::Agent>,
    parameter_worker: Option<thread::Thread>,
}

impl Queries {
    pub(super) fn wake_parameters(&self) {
        if let Some(worker) = &self.parameter_worker {
            worker.unpark();
        }
    }

    pub(super) fn cancel_parameters(&mut self) {
        if let Some(agent) = self.parameters.take() {
            agent.shutdown();
        }
    }

    pub(super) fn shutdown(&mut self) {
        self.cancel_parameters();
        if let Some(agent) = self.discovery.take() {
            agent.shutdown();
        }
        self.wake_parameters();
    }
}

pub(super) fn query_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .timeout_connect(Some(Duration::from_secs(2)))
        .timeout_resolve(Some(Duration::from_secs(2)))
        .proxy(None)
        .max_redirects(0)
        .build()
        .into()
}
pub(super) fn query(agent: &ureq::Agent, host: &str, path: &str) -> Result<V> {
    let body = agent
        .get(format!("http://{host}/{path}"))
        .call()?
        .into_body()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()?;
    Ok(serde_json::from_slice(&body)?)
}
fn collect(node: &V, out: &mut Vec<(String, V)>) {
    if let Some(key) = text(&node["FULL_PATH"]).strip_prefix(PREFIX)
        && let Some(value) = node["VALUE"].get(0)
    {
        out.push((key.into(), value.clone()));
    }
    if let Some(children) = node["CONTENTS"].as_object() {
        for child in children.values() {
            collect(child, out)
        }
    }
}

fn local_target(info: &V) -> Option<SocketAddr> {
    // Accept the loopback alias without resolving arbitrary advertised names.
    let ip = match text(&info["OSC_IP"]) {
        "localhost" => Ipv4Addr::LOCALHOST,
        address => address.parse::<Ipv4Addr>().ok()?,
    };
    let port = u16::try_from(info["OSC_PORT"].as_u64()?).ok()?;
    (port != 0 && (ip.is_loopback() || local_ips().contains(&ip)))
        .then(|| SocketAddr::from((ip, port)))
}

#[test]
fn feedback_stays_local_and_requires_a_valid_port() {
    for ip in ["localhost.example", "other.local", "192.0.2.1"] {
        assert!(local_target(&json!({"OSC_IP":ip,"OSC_PORT":9000})).is_none());
    }
    for port in [0, 65536] {
        assert!(local_target(&json!({"OSC_IP":"localhost","OSC_PORT":port})).is_none());
    }
}

fn load_parameters(state: &Shared, agent: &ureq::Agent, host: &str, generation: u64) -> Result<()> {
    let root = query(agent, host, "")?;
    let mut values = vec![];
    collect(&root, &mut values);
    let mut s = state.lock().unwrap();
    if !s.quit && s.inputs.osc.merge(generation, values) {
        s.log("OSCQuery parameters loaded");
    }
    Ok(())
}

// An avatar change can arrive during a slow HOST_INFO probe. Read from the
// last verified endpoint independently. Changing endpoints also advances the
// avatar generation, so merge() rejects responses from a previous server.
pub(super) fn parameters(state: Shared) {
    state.lock().unwrap().inputs.osc.queries.parameter_worker = Some(thread::current());
    let mut retry: Option<(u64, Instant)> = None;
    loop {
        let request = {
            let mut s = state.lock().unwrap();
            if s.quit {
                return;
            }
            let osc = &mut s.inputs.osc;
            // Capture the generation and its cancellation handle atomically.
            osc.parameter_request().map(|(host, generation)| {
                let agent = osc.queries.parameters.get_or_insert_with(query_agent);
                (host, generation, agent.clone())
            })
        };
        let Some((host, generation, agent)) = request else {
            thread::park();
            continue;
        };
        // A new avatar bypasses the retry delay. A pending wake for the
        // same avatar must not shorten it.
        if let Some((failed, deadline)) = retry
            && generation == failed
            && let Some(wait) = deadline.checked_duration_since(Instant::now())
        {
            thread::park_timeout(wait);
            continue;
        }
        if let Err(error) = load_parameters(&state, &agent, &host, generation) {
            let mut s = state.lock().unwrap();
            if s.quit || s.inputs.osc.generation != generation {
                continue;
            }
            if retry.is_none_or(|(failed, _)| failed != generation) {
                s.log(format!("OSCQuery {host}/: {error}, retrying"));
            }
            retry = Some((generation, Instant::now() + Duration::from_millis(500)));
        }
    }
}

pub(crate) fn discover(state: Shared) {
    let agent = query_agent();
    {
        let mut s = state.lock().unwrap();
        if s.quit {
            return;
        }
        s.inputs.osc.queries.discovery = Some(agent.clone());
    }
    let mut last_failure = None;
    loop {
        let (mut hosts, previous, generation, bulk, logs) = {
            let s = state.lock().unwrap();
            if s.quit {
                return;
            }
            (
                s.inputs.osc.candidates.clone(),
                s.inputs.osc.endpoint.as_ref().map(|(host, _)| host.clone()),
                s.inputs.osc.generation,
                s.inputs.osc.bulk,
                s.inputs.osc.diagnostics.port,
            )
        };
        if let Some(p) = logs {
            hosts.push(format!("127.0.0.1:{p}"))
        }
        if let Some(host) = previous {
            hosts.insert(0, host)
        }
        let mut found = None;
        let mut http_error = None;
        let mut checked = HashSet::new();
        for host in hosts {
            if state.lock().unwrap().quit {
                return;
            }
            if !checked.insert(host.clone()) {
                continue;
            }
            let info = match query(&agent, &host, "?HOST_INFO") {
                Ok(info) => info,
                Err(error) => {
                    http_error
                        .get_or_insert_with(|| format!("OSCQuery {host}/?HOST_INFO: {error}"));
                    continue;
                }
            };
            let Some(name) = info["NAME"].as_str() else {
                continue;
            };
            if !name.starts_with("VRChat-Client-") {
                state.lock().unwrap().inputs.osc.forget_host(&host);
                continue;
            }
            if let Some(target) = local_target(&info) {
                found = Some((host, target));
                break;
            }
        }
        if let Some((host, target)) = found {
            last_failure = None;
            let mut s = state.lock().unwrap();
            let reconnect = !matches!(s.inputs.osc.query, QueryStatus::Connected { .. });
            let changed = s.inputs.osc.select(&host, target);
            if changed || reconnect {
                s.log(format!("VRChat OSCQuery {host}, OSC {target}"));
            }
        } else {
            // Retain the endpoint identity across transient mDNS loss.
            let mut s = state.lock().unwrap();
            let status = if http_error.is_some() {
                QueryStatus::Failed
            } else if s.inputs.osc.scan_failed {
                QueryStatus::ScanFailed
            } else if checked.is_empty() {
                QueryStatus::Searching
            } else {
                QueryStatus::NotFound
            };
            if last_failure != Some(status) {
                last_failure = Some(status);
                s.log(http_error.unwrap_or_else(|| {
                    format!(
                        "OSCQuery scan: {status:?}, {} local candidates",
                        checked.len()
                    )
                }));
            }
            s.inputs.osc.query = status;
        }
        for _ in 0..if bulk { 50 } else { 5 } {
            thread::park_timeout(Duration::from_millis(100));
            let s = state.lock().unwrap();
            if s.quit || s.inputs.osc.generation != generation {
                break;
            }
        }
    }
}
