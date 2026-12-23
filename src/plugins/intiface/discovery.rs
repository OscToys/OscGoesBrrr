use super::config::Connection;
use crate::runtime::discovery::interface_ips;
use mdns_sd::ResolvedService;
use std::{
    collections::HashSet,
    net::{IpAddr, Ipv4Addr, SocketAddr},
};

pub const SERVICE: &str = "_intiface_engine._tcp.local.";

pub fn targets(info: &ResolvedService) -> Vec<String> {
    intiface_targets(info, &interface_ips().collect())
}

fn intiface_targets(info: &ResolvedService, local: &HashSet<IpAddr>) -> Vec<String> {
    let path = info
        .get_property_val_str("path")
        .unwrap_or("")
        .trim_start_matches('/');
    let url = |ip| {
        let socket = SocketAddr::new(ip, info.get_port());
        if path.is_empty() {
            format!("ws://{socket}")
        } else {
            format!("ws://{socket}/{path}")
        }
    };
    let addresses = info.get_addresses().iter().map(|addr| addr.to_ip_addr());
    let mut targets = vec![];
    // A local engine can advertise all adapters while listening only on loopback.
    if addresses
        .clone()
        .any(|ip| ip.is_loopback() || local.contains(&ip))
    {
        targets.push(url(Ipv4Addr::LOCALHOST.into()));
    }
    targets.extend(addresses.map(url));
    targets
}

pub(super) fn connection_urls(settings: &Connection, mut urls: Vec<String>) -> Vec<String> {
    let default = "ws://127.0.0.1:12345";
    if settings.use_intiface_mdns {
        // Prefer local advertisements, but keep the unconditional fallback last.
        urls.sort_by_key(|url| !url.starts_with("ws://127.0.0.1:"));
        urls.push(default.into());
        let mut seen = HashSet::new();
        urls.retain(|url| seen.insert(url.clone()));
        return urls;
    }
    let address = &settings.intiface_address;
    vec![if address.is_empty() {
        default.into()
    } else {
        address.replace("://localhost:", "://127.0.0.1:")
    }]
}

pub fn off_subnet(settings: &Connection) -> bool {
    if settings.use_intiface_mdns {
        return false;
    }
    let Ok(address) = url::Url::parse(&settings.intiface_address) else {
        return false;
    };
    let Some(url::Host::Ipv4(ip)) = address.host() else {
        return false;
    };
    !ip.is_loopback()
        && if_addrs::get_if_addrs().is_ok_and(|interfaces| {
            !interfaces.iter().any(|i| {
                if let if_addrs::IfAddr::V4(a) = &i.addr {
                    return (u32::from(a.ip) ^ u32::from(ip)) & u32::from(a.netmask) == 0;
                }
                false
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mdns() -> Connection {
        Connection {
            use_intiface_mdns: true,
            ..Default::default()
        }
    }
    fn intiface_urls(ips: &str, local: &str, port: u16, path: &str) -> Vec<String> {
        let info = mdns_sd::ServiceInfo::new(
            "_intiface_engine._tcp.local.",
            "Intiface",
            "test.local.",
            ips,
            port,
            &[("path", path)][..],
        )
        .unwrap()
        .as_resolved_service();
        let mut targets = intiface_targets(&info, &HashSet::from([local.parse().unwrap()]));
        // Separate announcements and IPv6 scopes can produce the same WebSocket URL.
        targets.extend_from_within(..);
        connection_urls(&mdns(), targets)
    }

    #[test]
    fn intiface_local_advertisement_tries_loopback_once_before_adapters() {
        let urls = intiface_urls("192.0.2.4,2001:db8::4", "192.0.2.4", 12345, "/");
        assert_eq!(urls[0], "ws://127.0.0.1:12345");
        assert_eq!(urls.len(), 3);
        assert!(urls.iter().any(|url| url == "ws://192.0.2.4:12345"));
        assert!(urls.iter().any(|url| url == "ws://[2001:db8::4]:12345"));
    }

    #[test]
    fn intiface_local_ipv6_preserves_advertised_port_and_path() {
        assert_eq!(
            intiface_urls("2001:db8::4", "2001:db8::4", 8888, "/bridge"),
            [
                "ws://127.0.0.1:8888/bridge",
                "ws://[2001:db8::4]:8888/bridge",
                "ws://127.0.0.1:12345",
            ]
        );
    }

    #[test]
    fn intiface_mixed_services_prioritize_local_and_keep_distinct_paths() {
        let settings = mdns();
        let urls = vec![
            "ws://192.0.2.1:12345".into(),
            "ws://127.0.0.1:12345/bridge".into(),
            "ws://192.0.2.1:12345/bridge".into(),
            "ws://192.0.2.1:12345".into(),
        ];
        assert_eq!(
            connection_urls(&settings, urls),
            [
                "ws://127.0.0.1:12345/bridge",
                "ws://192.0.2.1:12345",
                "ws://192.0.2.1:12345/bridge",
                "ws://127.0.0.1:12345",
            ]
        );
    }

    #[test]
    fn intiface_remote_advertisement_precedes_default_and_manual_ignores_mdns() {
        let urls = intiface_urls("192.0.2.8", "192.0.2.4", 8888, "bridge");
        assert_eq!(urls, ["ws://192.0.2.8:8888/bridge", "ws://127.0.0.1:12345"]);
        let manual = Connection {
            use_intiface_mdns: false,
            intiface_address: "ws://localhost:8765/custom".into(),
        };
        assert_eq!(
            connection_urls(&manual, urls),
            ["ws://127.0.0.1:8765/custom"]
        );
    }
}
