//! The built-in list and the concrete storage each plugin needs. Keeping
//! input and output state separate lets a device borrow input data during
//! a tick without cloning an avatar or locking a plugin a second time.
use super::{Plugin, audio, constant, intiface, vrchat};

pub static ALL: &[&dyn Plugin] = &[
    &intiface::Intiface,
    &vrchat::Vrchat,
    &audio::Audio,
    &constant::Constant,
];

#[derive(Default)]
pub struct PluginSettings {
    pub intiface: intiface::config::Connection,
    pub vrchat: vrchat::config::Connection,
}

#[derive(Default)]
pub struct Inputs {
    pub osc: vrchat::OscSession,
    pub audio: Option<audio::Level>,
}

#[derive(Default)]
pub struct OutputState {
    pub intiface: intiface::State,
}

#[derive(Default)]
pub struct CompiledOutputs {
    pub intiface: intiface::outputs::Outputs,
}

#[derive(Default, Clone, PartialEq)]
pub struct Views {
    pub intiface: intiface::Status,
    pub vrchat: vrchat::Status,
    pub debugger: vrchat::ParameterSnapshot,
}
