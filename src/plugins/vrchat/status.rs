//! Build home-page data only when visible state changes. Parameter values
//! have their own revision for the debugger and may change on every packet.
use super::{
    OscSession, OscStatus, QueryStatus,
    diagnostics::{Diagnostics, Warning},
};
use serde_json::Value as V;
use std::sync::Arc;

pub type Parameters = Arc<[(String, V)]>;

#[derive(Default, Clone, PartialEq)]
pub struct ParameterSnapshot {
    pub params: Parameters,
    generation: u64,
    revision: Option<u64>,
}

impl ParameterSnapshot {
    fn revision(session: &OscSession) -> Option<u64> {
        session.active().then_some(session.avatar.revision)
    }

    pub(super) fn changed(&self, session: &OscSession) -> bool {
        self.generation != session.generation || self.revision != Self::revision(session)
    }

    pub(super) fn new(session: &OscSession) -> Self {
        let revision = Self::revision(session);
        let params = if revision.is_some() {
            session
                .avatar
                .params
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        } else {
            Default::default()
        };
        Self {
            params,
            generation: session.generation,
            revision,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
struct AvatarKey {
    generation: u64,
    active: bool,
    parameters: usize,
    disabled: bool,
    supported: bool,
}

#[derive(Default, Clone, PartialEq)]
pub struct Status {
    pub zones: Vec<(String, String)>,
    pub ports: Option<(u16, u16)>,
    pub bulk: bool,
    pub query: QueryStatus,
    pub osc: OscStatus,
    pub diagnostics: Arc<Diagnostics>,
    avatar: AvatarKey,
}

impl Status {
    pub fn warnings(&self) -> impl Iterator<Item = &Warning> {
        let outdated = !self.zones.is_empty() && !self.avatar.supported;
        self.diagnostics
            .warnings
            .iter()
            .chain(outdated.then_some(&Warning::Outdated))
            .chain(self.avatar.disabled.then_some(&Warning::HapticsDisabled))
    }
}

impl OscSession {
    fn avatar_key(&self) -> AvatarKey {
        let active = self.active();
        AvatarKey {
            generation: self.generation,
            active,
            parameters: self.avatar.params.len(),
            disabled: active && self.avatar.haptics_disabled(),
            supported: self.avatar.has_supported_version,
        }
    }

    pub fn changed(&self, previous: &Status) -> bool {
        self.avatar_key() != previous.avatar
            || self.ports != previous.ports
            || self.diagnostics != previous.diagnostics
            || self.status() != previous.osc
            || self.bulk != previous.bulk
            || self.query != previous.query
    }

    pub fn snapshot(&self) -> Status {
        let avatar = self.avatar_key();
        let zones = if avatar.active {
            self.avatar
                .ids()
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect()
        } else {
            Vec::new()
        };
        Status {
            avatar,
            zones,
            ports: self.ports,
            diagnostics: self.diagnostics.clone(),
            bulk: self.bulk,
            osc: self.status(),
            query: self.query,
        }
    }
}
