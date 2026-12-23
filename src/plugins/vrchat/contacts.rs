use super::config::{SOCKET, TOUCH};
use crate::config::{Object, decode};
use anyhow::Result;
use serde::{Deserialize, Deserializer, de::IntoDeserializer};
use serde_json::Value as V;
use std::collections::HashSet;

pub struct Contacts {
    pub family: &'static str,
    include: HashSet<String>,
    exclude: HashSet<String>,
    pub hands: Interaction,
    pub depth: Interaction,
    pub frot: Mode,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Off,
    Movement,
    Proximity,
}

#[derive(Default, Deserialize)]
pub struct Interaction {
    #[serde(deserialize_with = "mode_string")]
    pub mode: Mode,
    #[serde(rename = "self")]
    own: bool,
    others: bool,
}

// A JSON enum can also be an externally tagged object. The saved contact
// mode has always been a string, even when the mode is off.
fn mode_string<'de, D: Deserializer<'de>>(input: D) -> Result<Mode, D::Error> {
    Mode::deserialize(<&str>::deserialize(input)?.into_deserializer())
}

impl Interaction {
    pub fn accepts(&self, party: usize) -> bool {
        [self.own, self.others][party]
    }
}

#[derive(Deserialize)]
struct Filter {
    include: Vec<String>,
    exclude: Vec<String>,
}

#[derive(Deserialize)]
struct ContactLink {
    filter: Object<Filter>,
    hands: Object<Interaction>,
}

#[derive(Deserialize)]
struct DepthLink {
    plugs: Object<Interaction>,
    sockets: Object<Interaction>,
}

impl Contacts {
    pub(super) fn new(family: &'static str, link: &V) -> Result<Self> {
        let contact: ContactLink = decode(link)?;
        let ids = |values: Vec<String>| {
            values
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let (depth, frot) = if family == TOUCH {
            (Interaction::default(), Mode::Off)
        } else {
            let DepthLink { plugs, sockets } = decode(link)?;
            if family == SOCKET {
                (plugs.0, sockets.0.mode)
            } else {
                (sockets.0, plugs.0.mode)
            }
        };
        Ok(Self {
            family,
            include: ids(contact.filter.0.include),
            exclude: ids(contact.filter.0.exclude),
            hands: contact.hands.0,
            depth,
            frot,
        })
    }

    pub fn accepts(&self, id: &str) -> bool {
        !self.exclude.contains(id) && (self.include.is_empty() || self.include.contains(id))
    }
}
