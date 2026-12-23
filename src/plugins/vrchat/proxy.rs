use std::sync::mpsc;
#[cfg(test)]
use std::time::Duration;
use std::{
    collections::HashSet,
    net::{Ipv4Addr, SocketAddr, ToSocketAddrs},
    thread,
};

// Only one lookup can be in flight. While DNS is blocked, the UDP loop
// drops superseded destinations and keeps processing incoming packets.
#[derive(Default)]
pub(super) struct ProxyTargets {
    requested: Vec<String>,
    pending: Option<mpsc::Receiver<(Vec<String>, Vec<SocketAddr>)>>,
    addresses: Vec<SocketAddr>,
}

impl ProxyTargets {
    pub(super) fn update(&mut self, targets: &[String]) {
        if self.requested != *targets {
            self.requested = targets.to_vec();
            self.addresses.clear();
        } else if self.pending.is_none() {
            return;
        }
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok((request, addresses)) if request == self.requested => {
                    self.pending = None;
                    self.addresses = addresses;
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                _ => self.pending = None,
            }
        }
        if targets.is_empty() {
            return;
        }
        // Numeric addresses are ready for the first packet, with no DNS.
        if let Ok(addrs) = targets
            .iter()
            .map(|t| t.parse::<std::net::SocketAddrV4>())
            .collect::<Result<Vec<_>, _>>()
        {
            self.addresses = addrs.into_iter().map(SocketAddr::V4).collect();
            return;
        }
        let request = targets.to_vec();
        let (sender, receiver) = mpsc::channel();
        self.pending = Some(receiver);
        thread::spawn(move || {
            let addresses = request
                .iter()
                .filter_map(|t| t.to_socket_addrs().ok()?.find(|a| a.is_ipv4()))
                .collect();
            let _ = sender.send((request, addresses));
        });
    }

    pub(super) fn destinations<'a>(
        &'a self,
        port: u16,
        local: &'a HashSet<Ipv4Addr>,
    ) -> impl Iterator<Item = &'a SocketAddr> {
        self.addresses.iter().filter(move |addr| {
            addr.port() != port
                || !(addr.ip().is_loopback() || local.iter().any(|ip| addr.ip() == *ip))
        })
    }
}

#[cfg(test)]
#[test]
fn superseded_lookups_cannot_restore_old_targets_or_forward_to_self() {
    let (tx, rx) = mpsc::channel();
    let mut targets = ProxyTargets {
        requested: vec!["old".into()],
        pending: Some(rx),
        addresses: vec!["127.0.0.1:1".parse().unwrap()],
    };
    let next = ["127.0.0.1:9001".into(), "127.0.0.1:9002".into()];
    targets.update(&next);
    assert!(targets.addresses.is_empty());
    tx.send((vec!["old".into()], vec!["127.0.0.1:1".parse().unwrap()]))
        .unwrap();
    for _ in 0..100 {
        targets.update(&next);
        if targets.pending.is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let ips = HashSet::new();
    let ports: Vec<_> = targets
        .destinations(9001, &ips)
        .map(SocketAddr::port)
        .collect();
    assert_eq!(ports, [9002]);
    targets.update(&[]);
    assert!(targets.addresses.is_empty());
}
