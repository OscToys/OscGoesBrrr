use super::*;

#[derive(Default)]
pub(in crate::ui) struct HomeState {
    pub dismissed_update: Option<crate::update::Status>,
    pub overflow: bool,
    pub scroll: gpui::ScrollHandle,
}

impl Desktop {
    pub(in crate::ui) fn render_home(
        &mut self,
        c: &V,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.config.ready() {
            return stack();
        }
        let system = self.panel("system", false, window, cx);
        let header = system.header(56., self.t("systemSettings"), None, None);
        let mut rows = vec![system.section(header, || inner().child(self.beta_updates(c, cx)))];
        rows.extend(
            crate::plugins::ALL
                .iter()
                .filter_map(|p| p.home_panel(self, c, window, cx)),
        );
        rows.extend(self.output_rows(c, window, cx));
        accordion_group(rows, false)
    }
}

#[cfg(test)]
mod tests;
