//! Link kinds describe the JSON format, editor and compiled input together.
//! Only legacy documents identify a link by kind alone.
use super::{ALL, Plugin};
use crate::{
    config::text,
    routing::{Modifier, Source},
    ui::prelude::{Context, Desktop, Div, Window, column, px},
};
use anyhow::{Context as _, Result};
use gpui::Styled;
use serde_json::{Value as V, json};

pub trait InputPlugin: Plugin {
    fn init_link(&self, _kind: &str, _link: &mut V) {}
    fn migrate_link(&self, _kind: &str, _link: &mut V, _version: u64) -> Result<()> {
        Ok(())
    }
    fn compile(&self, kind: &'static str, link: &V) -> Result<Source>;

    fn summary(&self, _app: &Desktop, _link: &V) -> Option<Div> {
        None
    }

    fn editor(
        &self,
        _app: &mut Desktop,
        _config: &V,
        _path: &str,
        _linear: bool,
        _window: &mut Window,
        _cx: &mut Context<Desktop>,
    ) -> Div {
        link_body()
    }
}

pub(super) fn link_body() -> Div {
    column().gap(px(10.)).line_height(px(22.))
}

pub struct LinkKind {
    pub input: &'static dyn InputPlugin,
    pub id: &'static str,
    pub label: &'static str,
    pub modifiers: &'static [Modifier],
    pub default: bool,
}

impl LinkKind {
    pub fn all() -> impl Iterator<Item = &'static Self> {
        ALL.iter().flat_map(|plugin| plugin.links())
    }

    pub fn from_link(link: &V) -> Option<&'static Self> {
        Self::find(text(&link["plugin"]), text(&link["kind"]))
    }

    pub fn find(plugin: &str, kind: &str) -> Option<&'static Self> {
        super::find(plugin)?.links().iter().find(|k| kind == k.id)
    }

    pub fn create(&self) -> V {
        let mut link = json!({"plugin":self.input.id(),"kind":self.id});
        self.input.init_link(self.id, &mut link);
        if !self.modifiers.is_empty() {
            link["mutators"] = json!([]);
        }
        link
    }

    pub fn migrate(link: &mut V, version: u64) -> Result<()> {
        let id = text(&link["kind"]);
        let kind = Self::all()
            .find(|k| k.id == id)
            .with_context(|| format!("Unknown legacy link {id}"))?;
        link["plugin"] = json!(kind.input.id());
        kind.input.migrate_link(kind.id, link, version)
    }
}

#[cfg(any(test, feature = "preview"))]
pub fn new_link(id: &str) -> V {
    LinkKind::all()
        .find(|k| k.id == id)
        .unwrap_or_else(|| panic!("Unknown link type {id}"))
        .create()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_menu_entry_creates_a_valid_routable_link() {
        let mut ids = HashSet::new();
        for kind in LinkKind::all() {
            // The pre-plugin config format has only this ID to identify an input.
            assert!(ids.insert(kind.id));
            let mut link = kind.create();
            assert_eq!(LinkKind::from_link(&link).unwrap().id, kind.id);
            let route = crate::routing::Route::new(&json!([link]));
            assert!(route.uses(kind.input.id()));
            link["plugin"] = json!("unavailable");
            assert!(LinkKind::from_link(&link).is_none());
            let route = crate::routing::Route::new(&json!([link]));
            assert!(!route.uses(kind.input.id()));
            assert_eq!(route.len(), 1);
        }
    }

    #[test]
    fn modifier_choices_match_validation() {
        for kind in LinkKind::all() {
            let mut link = kind.create();
            if kind.modifiers.is_empty() {
                assert!(link.get("mutators").is_none());
                continue;
            }
            for spec in [Modifier::SCALE, Modifier::DEAD_ZONE] {
                link["mutators"] = json!([{"kind":spec.kind, (spec.field):spec.default}]);
                let allowed = kind.modifiers.iter().any(|m| m.kind == spec.kind);
                assert_eq!(
                    crate::routing::Route::try_new(&json!([link])).is_ok(),
                    allowed
                );
                link["mutators"][0][spec.field] = json!("bad");
                assert!(crate::routing::Route::try_new(&json!([link])).is_err());
            }
        }
    }
}
