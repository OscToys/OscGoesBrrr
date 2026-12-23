use crate::plugins::{links::link_body, vrchat::config::PARAM};
use crate::ui::prelude::*;

impl Desktop {
    pub(in crate::plugins::vrchat) fn vrchat_summary(&self, l: &V) -> Div {
        if l["kind"] != PARAM {
            return self.contact_summary(l);
        }
        small(if text(&l["parameter"]).is_empty() {
            self.t("unset")
        } else {
            text(&l["parameter"]).to_string()
        })
    }

    pub(in crate::plugins::vrchat) fn vrchat_link(
        &mut self,
        c: &V,
        path: &str,
        linear: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let l = c.pointer(path).unwrap();
        let body = link_body();
        if l["kind"] == PARAM {
            body.child(self.field(
                c,
                (FieldRole::RequiredText, &format!("{path}/parameter")),
                String::new(),
                &self.t("parameter"),
                window,
                cx,
            ))
        } else {
            self.contacts(body, c, path, linear, window, cx)
        }
    }
}
