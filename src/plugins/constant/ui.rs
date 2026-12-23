use super::level;
use crate::ui::prelude::*;

pub(super) fn summary(link: &V) -> Div {
    small(percentage(level(link)))
}

impl Desktop {
    pub(super) fn constant_link(
        &mut self,
        c: &V,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = self.t("level");
        let level = percentage(level(c.pointer(path).unwrap()));
        stack()
            .line_height(px(20.))
            .gap(px(4.))
            .child(format!("{label} ({level})"))
            .child(self.slider(&format!("{path}/level"), label, 100., window, cx))
    }
}
