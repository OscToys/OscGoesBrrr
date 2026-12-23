use super::{Avatar, diagnostics::Diagnostics};
use serde_json::Value as V;
use std::{
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum OscStatus {
    #[default]
    SocketStarting,
    WaitingForFirstPacket,
    Connected,
    Stale,
    Error(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum QueryStatus {
    #[default]
    NotFound,
    Failed,
    Connected {
        query_port: Option<u16>,
        osc_port: Option<u16>,
    },
}

/// One generation identifies the avatar whose live UDP values may be merged
/// with an in-flight OSCQuery response.
#[derive(Default)]
pub struct OscSession {
    pub avatar: Avatar,
    pub diagnostics: Arc<Diagnostics>,
    pub candidates: Vec<String>,
    pub generation: u64,
    pub bulk: bool,
    pub ports: Option<(u16, u16)>,
    pub query: QueryStatus,
    pub error: Option<String>,
    pub(super) endpoint: Option<(String, SocketAddr)>,
    pub(super) last_packet: Option<Instant>,
}

impl OscSession {
    pub fn received_packet(&mut self) {
        if self.generation == 0 {
            self.reset();
        }
        self.last_packet = Some(Instant::now());
    }

    pub fn active_avatar(&self) -> &Avatar {
        static SILENT: std::sync::LazyLock<Avatar> = std::sync::LazyLock::new(Avatar::default);
        if self.active() { &self.avatar } else { &SILENT }
    }

    pub fn active(&self) -> bool {
        self.bulk && self.fresh()
    }

    fn fresh(&self) -> bool {
        self.last_packet
            .is_some_and(|t| t.elapsed() < Duration::from_secs(15))
    }

    // OSC packets can arrive before OSCQuery finishes loading the avatar.
    pub fn status(&self) -> OscStatus {
        if let Some(error) = &self.error {
            OscStatus::Error(error.clone())
        } else if self.ports.is_none() {
            OscStatus::SocketStarting
        } else if self.last_packet.is_none() {
            OscStatus::WaitingForFirstPacket
        } else if !self.fresh() {
            OscStatus::Stale
        } else {
            OscStatus::Connected
        }
    }

    pub fn connected_endpoint(&self) -> Option<&(String, SocketAddr)> {
        self.endpoint
            .as_ref()
            .filter(|_| matches!(self.query, QueryStatus::Connected { .. }))
    }

    pub(super) fn reset(&mut self) {
        self.avatar = Avatar::default();
        self.bulk = false;
        self.generation += 1;
    }

    pub(super) fn select(&mut self, host: &str, target: SocketAddr) -> bool {
        self.query = QueryStatus::Connected {
            query_port: host
                .rsplit_once(':')
                .and_then(|(_, port)| port.parse().ok()),
            osc_port: Some(target.port()),
        };
        if let Some((previous, addr)) = &self.endpoint {
            if previous == host && *addr == target {
                return false;
            }
            // Discovery can finish after the first UDP packet. Only discard
            // earlier values when replacing an established endpoint.
            self.reset();
            self.last_packet = None;
        }
        self.endpoint = Some((host.to_owned(), target));
        true
    }

    pub(super) fn merge(&mut self, generation: u64, values: Vec<(String, V)>) -> bool {
        if generation != self.generation || self.bulk {
            return false;
        }
        for (key, value) in values {
            if !self.avatar.params.contains_key(&key) {
                self.avatar.set(&key, value);
            }
        }
        self.bulk = true;
        true
    }
}
