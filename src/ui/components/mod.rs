use super::theme;
use gpui::{App, Div, Entity, SharedString, Stateful, Window, div, prelude::*, px, rgb};

mod accordion;
mod autocomplete;
pub(crate) use autocomplete::autocomplete;
mod button;
mod dialog;
mod icons;
mod layout;
pub(crate) mod motion;
mod rounded_clip;
mod slider;
mod switch;
mod text_field;
mod wheel;
pub(crate) use wheel::Wheel;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(super) use windows::title_bar;

pub(crate) use accordion::{AccordionRow, Panel, accordion, accordion_group, heading};
pub(crate) use button::{
    Actionable, button, choice_group, delete_button, menu_trigger, outlined, outlined_frame,
};
pub(crate) use dialog::install_prompts;
pub(super) use icons::vector;
pub(crate) use layout::*;
pub(crate) use rounded_clip::RoundedClip;
pub(crate) use slider::{percent_slider, percentage};
pub(crate) use switch::{switch, switch_description};
pub(crate) use text_field::{FieldOutline, TextFields, text_field};
