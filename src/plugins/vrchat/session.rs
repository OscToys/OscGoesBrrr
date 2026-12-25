use super::{Avatar, diagnostics::Diagnostics, oscquery::Queries};
use serde_json::Value as V;
use std::{
    collections::{HashSet, VecDeque},
    net::{Ipv4Addr, SocketAddr},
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
    Searching,
    NotFound,
    Failed,
    ScanFailed,
    Connected {
        query_port: Option<u16>,
        osc_port: Option<u16>,
    },
}

impl QueryStatus {
    pub(super) fn unavailable(self) -> bool {
        matches!(self, Self::Failed | Self::NotFound | Self::ScanFailed)
    }
}

/// One generation identifies the avatar whose live UDP values may be merged
/// with an in-flight OSCQuery response.
#[derive(Default)]
pub struct OscSession {
    pub avatar: Avatar,
    pub diagnostics: Arc<Diagnostics>,
    pub candidates: Vec<String>,
    pub scan_failed: bool,
    pub generation: u64,
    pub bulk: bool,
    pub ports: Option<(u16, u16)>,
    pub query: QueryStatus,
    pub error: Option<String>,
    pub(super) endpoint: Option<(String, SocketAddr)>,
    pub(super) queries: Queries,
    pub(super) last_packet: Option<Instant>,
    // Until the first successful merge, an explicit /avatar/change marks
    // the live UDP values as belonging to a newly announced avatar.
    pending_avatar: bool,
    feedback_verified: bool,
    pub(super) levels: VecDeque<f32>,
}

impl OscSession {
    pub fn received_packet(&mut self) {
        let first = self.last_packet.is_none();
        if !self.fresh() {
            // Resume before applying this message, which may itself contain
            // the first movement since the pause. No new bulk fetch is needed.
            if self.bulk && !first {
                self.avatar.start_tracking();
                // A sleeping device worker can miss the entire silent interval.
                // Its next tick must not differentiate across the gap.
                self.generation += 1;
            }
            if !matches!(self.query, QueryStatus::Connected { .. }) {
                self.feedback_verified = false;
            }
        }
        self.last_packet = Some(Instant::now());
        if first {
            self.wake_parameters();
        }
    }

    // A generation identifies a snapshot. Only a message on this stream
    // establishes that it is time to fetch one.
    pub(super) fn parameter_request(&self) -> Option<(String, u64)> {
        self.last_packet?;
        let (host, _) = self.endpoint.as_ref()?;
        (!self.bulk).then(|| (host.clone(), self.generation))
    }

    pub(super) fn end_stream(&mut self) {
        self.invalidate_snapshot();
        self.last_packet = None;
        self.pending_avatar = false;
        self.avatar = Avatar::default();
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

    pub(super) fn feedback_target(&self, local: &HashSet<Ipv4Addr>) -> Option<SocketAddr> {
        let (_, target) = self.endpoint.as_ref()?;
        // Keep the last verified OSC destination through transient HTTP
        // failures only while this avatar's UDP stream is still live.
        if !matches!(self.query, QueryStatus::Connected { .. })
            && !(self.feedback_verified && self.active())
        {
            return None;
        }
        (target.ip().is_loopback() || local.iter().any(|ip| target.ip() == *ip)).then_some(*target)
    }

    fn invalidate_snapshot(&mut self) {
        self.levels.clear();
        self.queries.cancel_parameters();
        self.bulk = false;
        self.feedback_verified = false;
        self.generation += 1;
    }

    pub(super) fn avatar_changed(&mut self) {
        self.invalidate_snapshot();
        self.avatar = Avatar::default();
        self.pending_avatar = true;
        self.wake_parameters();
    }

    fn detach_host(&mut self) {
        self.endpoint = None;
        if self.pending_avatar && self.fresh() {
            // Rediscovery can lag behind the new avatar's first (and only)
            // UDP messages. Invalidate the HTTP request, keeping those values.
            self.invalidate_snapshot();
        } else {
            self.end_stream();
        }
    }

    fn wake_parameters(&self) {
        if self.last_packet.is_some() {
            self.queries.wake_parameters();
        }
    }

    // A different service can take over a cached port. Invalidate pending
    // responses from that server as well as the feedback destination.
    pub(super) fn forget_host(&mut self, host: &str) {
        if self
            .endpoint
            .as_ref()
            .is_some_and(|(current, _)| current == host)
        {
            self.detach_host();
        }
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
                self.feedback_verified = true;
                return false;
            }
            self.detach_host();
        }
        self.endpoint = Some((host.to_owned(), target));
        self.feedback_verified = true;
        self.wake_parameters();
        true
    }

    pub(super) fn merge(&mut self, generation: u64, values: Vec<(String, V)>) -> bool {
        if self.last_packet.is_none() || generation != self.generation || self.bulk {
            return false;
        }
        for (key, value) in values {
            if !self.avatar.params.contains_key(&key) {
                self.avatar.set(&key, value);
            }
        }
        self.avatar.start_tracking();
        self.pending_avatar = false;
        self.bulk = true;
        true
    }
}
