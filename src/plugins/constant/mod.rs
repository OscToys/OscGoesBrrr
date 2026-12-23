mod ui;

use super::{
    Plugin,
    links::{InputPlugin, LinkKind},
};
use crate::{
    routing::{Sample, Source},
    ui::prelude::*,
};
use anyhow::Result;
use serde::Deserialize;

#[derive(Deserialize)]
struct ConstantLink {
    level: f64,
}

pub struct Constant;

impl Plugin for Constant {
    super::plugin_id!("constant");

    fn links(&self) -> &'static [LinkKind] {
        &[LinkKind {
            input: &Constant,
            id: "constant",
            label: "constant",
            modifiers: &[],
            default: false,
        }]
    }
}

impl InputPlugin for Constant {
    fn init_link(&self, _kind: &str, link: &mut V) {
        link["level"] = json!(0.1);
    }

    fn compile(&self, kind: &'static str, link: &V) -> Result<Source> {
        let ConstantLink { level } = crate::config::decode(link)?;
        Ok(Box::new(move |_, linear| {
            if linear {
                Vec::new()
            } else {
                vec![Sample::level(kind, level)]
            }
        }))
    }

    fn summary(&self, _app: &Desktop, link: &V) -> Option<Div> {
        Some(ui::summary(link))
    }

    fn editor(
        &self,
        app: &mut Desktop,
        config: &V,
        path: &str,
        _linear: bool,
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Div {
        app.constant_link(config, path, window, cx)
    }
}

fn level(link: &V) -> f64 {
    crate::config::decode::<ConstantLink>(link).map_or(0., |c| c.level)
}
