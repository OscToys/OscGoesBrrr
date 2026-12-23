//! Bind reusable controls to the current settings document and runtime.
use super::*;

mod controls;
mod fields;
mod items;
#[cfg(test)]
mod tests;
mod value;

pub(crate) use controls::ToggleKind;
pub(crate) use fields::TextBinding;
pub(crate) use items::Removal;
pub(crate) use value::FieldRole;

impl Desktop {
    pub(in crate::ui) fn clear_fields(&mut self) {
        self.fields = TextFields::default();
        self.sliders.clear();
    }

    /// Only publish validated edits that survived normalization. List editors
    /// also use this result to keep their indices aligned with the document.
    pub(crate) fn change(&mut self, edit: impl FnOnce(&mut V), cx: &mut Context<Self>) -> bool {
        let mut config = (*self.config.data).clone();
        edit(&mut config);
        let changed = match self.config.edit(config) {
            Ok(changed) => {
                if changed {
                    self.publish();
                }
                self.error.clear();
                changed
            }
            Err(e) => {
                self.error = format!("{e:#}");
                false
            }
        };
        cx.notify();
        changed
    }
}
