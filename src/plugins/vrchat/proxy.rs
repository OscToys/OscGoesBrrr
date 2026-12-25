use crate::runtime::Shared;
use std::{
    collections::{HashSet, VecDeque},
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket},
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const REFRESH: Duration = Duration::from_secs(30);
const MAX_LOOKUPS: usize = 4;
// Buffer only during lookup, including the wait for a resolver slot.
// Never replay an old stream after a network change or DNS retry.
const MAX_QUEUED: usize = 32;
const MAX_AGE: Duration = Duration::from_millis(500);

enum Resolution {
    Fixed,
    Scheduled(Instant),
    Pending,
}

impl Resolution {
    fn due(&self, now: Instant) -> bool {
        matches!(self, Self::Scheduled(at) if *at <= now)
    }

    fn awaiting_address(&self, now: Instant) -> bool {
        matches!(self, Self::Pending) || self.due(now)
    }
}

struct Target {
    name: Arc<str>,
    address: Option<SocketAddrV4>,
    queued: VecDeque<(Instant, Arc<[u8]>)>,
    resolution: Resolution,
    retry: Duration,
    last_error: Option<Instant>,
}

impl Target {
    fn new(name: &str, now: Instant) -> Self {
        let address = if let Some(port) = name.strip_prefix("localhost:") {
            port.parse()
                .ok()
                .map(|port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
        } else {
            name.parse().ok()
        };
        Self {
            name: name.into(),
            address,
            queued: VecDeque::new(),
            resolution: if address.is_some() || name.is_empty() {
                Resolution::Fixed
            } else {
                Resolution::Scheduled(now)
            },
            retry: Duration::from_secs(1),
            last_error: None,
        }
    }

    fn report(&mut self, state: &Shared, now: Instant, action: &str, error: io::Error) {
        if self.last_error.is_none_or(|last| now - last >= REFRESH) {
            self.last_error = Some(now);
            state.lock().unwrap().log(format!(
                "OSC proxy {action} failed for {}: {error}",
                self.name
            ));
        }
    }

    fn resolved(&mut self, result: io::Result<SocketAddrV4>, now: Instant, state: &Shared) {
        match result {
            Ok(addr) => {
                self.address = Some(addr);
                self.resolution = Resolution::Scheduled(now + REFRESH);
                self.retry = Duration::from_secs(1);
            }
            Err(error) => {
                self.address = None;
                self.queued.clear();
                self.resolution = Resolution::Scheduled(now + self.retry);
                self.retry = (self.retry * 2).min(REFRESH);
                self.report(state, now, "lookup", error);
            }
        }
    }

    fn expire_packets(&mut self, now: Instant) {
        while self
            .queued
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) > MAX_AGE)
        {
            self.queued.pop_front();
        }
    }

    fn enqueue(&mut self, now: Instant, packet: Arc<[u8]>) {
        if self.queued.len() == MAX_QUEUED {
            self.queued.pop_front();
        }
        self.queued.push_back((now, packet));
    }
}

struct Lookup {
    target: Arc<str>,
    worker: JoinHandle<io::Result<SocketAddrV4>>,
}

fn resolve(name: &str) -> io::Result<SocketAddrV4> {
    name.to_socket_addrs()?
        .find_map(|addr| match addr {
            SocketAddr::V4(ip) => Some(ip),
            _ => None,
        })
        .ok_or_else(|| io::Error::other("no IPv4 address"))
}

#[derive(Default)]
pub(super) struct ProxyTargets {
    targets: Vec<Target>,
    pending: Vec<Lookup>,
}

impl ProxyTargets {
    pub(super) fn invalidate(&mut self) {
        // Retired lookups still count against the concurrency limit. A new
        // target gets a new identity, even if it has the same hostname.
        self.targets.clear();
    }

    pub(super) fn update(&mut self, names: &[String], state: &Shared) {
        self.poll(names, state, Instant::now(), resolve);
    }

    fn poll(
        &mut self,
        names: &[String],
        state: &Shared,
        now: Instant,
        lookup: fn(&str) -> io::Result<SocketAddrV4>,
    ) {
        if self
            .targets
            .iter()
            .map(|t| t.name.as_ref())
            .ne(names.iter().map(String::as_str))
        {
            let mut previous = std::mem::take(&mut self.targets);
            for name in names {
                let target = match previous.iter().position(|t| t.name.as_ref() == name) {
                    Some(i) => previous.swap_remove(i),
                    None => Target::new(name, now),
                };
                self.targets.push(target);
            }
        }
        let mut i = 0;
        while i < self.pending.len() {
            if !self.pending[i].worker.is_finished() {
                i += 1;
                continue;
            }
            let Lookup { target, worker } = self.pending.swap_remove(i);
            if let Some(current) = self
                .targets
                .iter_mut()
                .find(|t| Arc::ptr_eq(&t.name, &target))
            {
                let result = worker
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("resolver exited")));
                current.resolved(result, now, state);
            }
        }
        for target in &mut self.targets {
            if self.pending.len() >= MAX_LOOKUPS {
                break;
            }
            if target.resolution.due(now) {
                target.resolution = Resolution::Pending;
                let name = target.name.clone();
                match thread::Builder::new().spawn(move || lookup(&name)) {
                    Ok(worker) => self.pending.push(Lookup {
                        target: target.name.clone(),
                        worker,
                    }),
                    Err(error) => target.resolved(Err(error), now, state),
                }
            }
        }
    }

    pub(super) fn forward(
        &mut self,
        socket: &UdpSocket,
        packet: Option<&[u8]>,
        port: u16,
        local: &HashSet<Ipv4Addr>,
        state: &Shared,
    ) {
        let now = Instant::now();
        // Forward directly from the receive buffer when possible. Unresolved
        // destinations share a single owned copy of this datagram.
        let mut buffered = None;
        for target in &mut self.targets {
            target.expire_packets(now);
            let Some(addr) = target.address else {
                if let Some(packet) = packet
                    && target.resolution.awaiting_address(now)
                {
                    let data = buffered.get_or_insert_with(|| Arc::from(packet));
                    target.enqueue(now, Arc::clone(data));
                }
                continue;
            };
            if addr.port() == port && (addr.ip().is_loopback() || local.contains(addr.ip())) {
                target.queued.clear();
                continue;
            }
            let send = |target: &mut Target, packet: &[u8]| {
                if let Err(error) = socket.send_to(packet, addr) {
                    target.report(state, now, "send", error);
                }
            };
            while let Some((_, queued)) = target.queued.pop_front() {
                send(target, &queued);
            }
            if let Some(packet) = packet {
                send(target, packet);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finish(targets: &mut ProxyTargets, names: &[String], state: &Shared, now: Instant) {
        let start = Instant::now();
        while !targets.pending.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(1));
            targets.poll(names, state, now, |_| panic!("unexpected lookup"));
        }
    }

    #[test]
    fn normalized_loopback_forwards_the_first_datagram_without_a_lookup() {
        let state = Shared::default();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let address = receiver.local_addr().unwrap();
        let port = sender.local_addr().unwrap().port();
        let mut config = crate::config::defaults();
        let mut targets = ProxyTargets::default();
        for name in [address.to_string(), address.port().to_string()] {
            config["plugins"]["vrchat"]["oscProxy"] = serde_json::json!([name]);
            let names = crate::runtime::Settings::new(&config)
                .plugins
                .vrchat
                .osc_proxy;
            targets.invalidate();
            targets.update(&names, &state);
            assert!(targets.pending.is_empty());
            targets.forward(&sender, Some(b"first"), port, &HashSet::new(), &state);
            let mut buf = [0; 5];
            assert_eq!(receiver.recv(&mut buf).unwrap(), 5);
            assert_eq!(&buf, b"first");
        }
    }

    #[test]
    fn queued_packets_survive_reordering_and_drain_without_another_packet() {
        let state = Shared::default();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let port = sender.local_addr().unwrap().port();
        let names = [format!("test:{}", receiver.local_addr().unwrap().port())];
        let mut targets = ProxyTargets::default();
        let now = Instant::now();
        let local = HashSet::new();
        targets.poll(&names, &state, now, |name| {
            Ok(name.replace("test", "127.0.0.1").parse().unwrap())
        });
        targets.forward(&sender, Some(b"first"), port, &local, &state);
        let edited = [String::new(), names[0].clone()];
        finish(&mut targets, &edited, &state, now);
        targets.forward(&sender, None, port, &local, &state);
        let mut buf = [0; 5];
        assert_eq!(receiver.recv(&mut buf).unwrap(), 5);
        assert_eq!(&buf, b"first");
        targets.update(&names, &state);
        assert!(targets.pending.is_empty());
        targets.forward(&sender, Some(b"again"), port, &local, &state);
        assert_eq!(receiver.recv(&mut buf).unwrap(), 5);
        assert_eq!(&buf, b"again");
    }

    #[test]
    fn first_datagram_survives_the_wait_for_a_resolver_slot() {
        let state = Shared::default();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let port = sender.local_addr().unwrap().port();
        let mut names = vec![format!("test:{port}"); MAX_LOOKUPS];
        names.push(format!("test:{}", receiver.local_addr().unwrap().port()));
        let mut targets = ProxyTargets::default();
        let now = Instant::now();
        let local = HashSet::new();
        let lookup = |name: &str| Ok(name.replace("test", "127.0.0.1").parse().unwrap());
        targets.poll(&names, &state, now, lookup);
        assert_eq!(targets.pending.len(), MAX_LOOKUPS);
        targets.forward(&sender, Some(b"first"), port, &local, &state);
        while !targets.pending.is_empty() {
            assert!(now.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(1));
            targets.poll(&names, &state, now, lookup);
        }
        targets.forward(&sender, None, port, &local, &state);
        let mut buf = [0; 5];
        assert_eq!(receiver.recv(&mut buf).unwrap(), 5);
        assert_eq!(&buf, b"first");
        sender.set_nonblocking(true).unwrap();
        assert_eq!(
            sender.recv(&mut buf).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn stalled_lookups_expire_old_packets_and_never_replay_across_retries() {
        let state = Shared::default();
        let now = Instant::now();
        let mut target = Target::new("test:1234", now);
        target.resolution = Resolution::Pending;
        target.enqueue(now, Arc::from(&b"old"[..]));
        let later = now + MAX_AGE + Duration::from_millis(1);
        target.enqueue(later, Arc::from(&b"current"[..]));
        target.expire_packets(later);
        assert_eq!(target.queued.len(), 1);
        assert_eq!(&*target.queued[0].1, b"current");
        target.resolved(Err(io::Error::other("offline")), later, &state);
        assert!(!target.resolution.awaiting_address(later));
        assert!(target.queued.is_empty());
    }

    #[test]
    fn pending_packets_are_bounded_and_discarded_on_network_change() {
        let state = Shared::default();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let names = [format!("test:{port}")];
        let mut targets = ProxyTargets::default();
        let now = Instant::now();
        let local = HashSet::new();
        targets.poll(&names, &state, now, |name| {
            Ok(name.replace("test", "127.0.0.1").parse().unwrap())
        });
        for _ in 0..MAX_QUEUED + 1 {
            targets.forward(&socket, Some(b"old"), port, &local, &state);
        }
        assert_eq!(targets.targets[0].queued.len(), MAX_QUEUED);
        targets.invalidate();
        targets.poll(&names, &state, now, |_| Ok("127.0.0.1:1".parse().unwrap()));
        finish(&mut targets, &names, &state, now);
        assert!(targets.targets[0].queued.is_empty());
        assert_eq!(targets.targets[0].address.unwrap().port(), 1);
    }

    #[test]
    fn numeric_targets_work_immediately_and_old_lookups_cannot_forward_to_self() {
        let state = Shared::default();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let port = sender.local_addr().unwrap().port();
        let ips = HashSet::new();
        let mut targets = ProxyTargets::default();
        let now = Instant::now();
        let names = [
            "pending:9002".into(),
            sender.local_addr().unwrap().to_string(),
            receiver.local_addr().unwrap().to_string(),
        ];
        targets.poll(&names, &state, now, |_| Ok("127.0.0.1:1".parse().unwrap()));
        targets.forward(&sender, Some(b"osc"), port, &ips, &state);
        let mut buf = [0; 3];
        assert_eq!(receiver.recv(&mut buf).unwrap(), 3);
        assert_eq!(&buf, b"osc");
        sender.set_nonblocking(true).unwrap();
        assert_eq!(
            sender.recv(&mut buf).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        targets.update(&names[1..], &state);
        finish(&mut targets, &names[1..], &state, now);
        assert_eq!(targets.targets[0].address.unwrap().port(), port);
        targets.update(&[], &state);
        assert!(targets.targets.is_empty());
    }

    #[test]
    fn independent_lookups_retry_refresh_and_ignore_superseded_networks() {
        let names = ["offline:9002".into(), "online:9003".into()];
        let state = Shared::default();
        let mut targets = ProxyTargets::default();
        let now = Instant::now();
        targets.poll(&names, &state, now, |name| match name {
            "offline:9002" => Err(io::Error::other("offline")),
            _ => Ok("127.0.0.1:9003".parse().unwrap()),
        });
        finish(&mut targets, &names, &state, now);
        assert_eq!(targets.targets[0].address, None);
        assert_eq!(targets.targets[1].address.unwrap().port(), 9003);
        assert_eq!(state.lock().unwrap().logs.len(), 1);
        let retry = now + Duration::from_secs(1);
        targets.poll(&names, &state, retry, |_| {
            Ok("127.0.0.1:9002".parse().unwrap())
        });
        finish(&mut targets, &names, &state, retry);
        assert_eq!(targets.targets[0].address.unwrap().port(), 9002);
        let refresh = retry + REFRESH;
        targets.poll(&names, &state, refresh, |_| {
            Ok("127.0.0.2:9002".parse().unwrap())
        });
        finish(&mut targets, &names, &state, refresh);
        assert_eq!(
            *targets.targets[0].address.unwrap().ip(),
            Ipv4Addr::new(127, 0, 0, 2)
        );
        targets.invalidate();
        targets.poll(&names, &state, refresh, |_| {
            Err(io::Error::other("changed network"))
        });
        finish(&mut targets, &names, &state, refresh);
        assert!(targets.targets.iter().all(|t| t.address.is_none()));
    }

    #[test]
    fn send_errors_are_visible_and_rate_limited() {
        let state = Shared::default();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut targets = ProxyTargets::default();
        targets.update(&["127.0.0.1:9002".into()], &state);
        for _ in 0..2 {
            targets.forward(&socket, Some(&[0; 65536]), 9001, &HashSet::new(), &state);
        }
        let s = state.lock().unwrap();
        assert_eq!(s.logs.len(), 1);
        assert!(s.logs[0].contains("send failed for 127.0.0.1:9002"));
    }
}
