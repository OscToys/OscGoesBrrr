use crate::ui::prelude::*;
use gpui::{App, MouseButton};
use gpui_component::VirtualListScrollHandle;
use grid::ParameterGrid;

mod cell;
mod grid;

const SEARCH_HEIGHT: f32 = 39.;
const PANEL_GAP: f32 = 12.;
const BORDER: f32 = 1.;

pub(crate) struct DebuggerState {
    pub search: String,
    pub scroll: VirtualListScrollHandle,
    grid: ParameterGrid,
}

impl Default for DebuggerState {
    fn default() -> Self {
        Self {
            search: String::new(),
            scroll: VirtualListScrollHandle::new(),
            grid: ParameterGrid::default(),
        }
    }
}

fn panel() -> Div {
    stack()
        .bg(rgb(theme::TABLE))
        .rounded(px(8.))
        .border(px(BORDER))
        .border_color(rgb(theme::TABLE_BORDER))
}

impl Desktop {
    pub(crate) fn update_search(&mut self, value: String) {
        // Typing another matching character should not move the current rows.
        let state = &mut self.debugger;
        let params = &self.snap.views.debugger.params;
        if state.scroll.offset().y != px(0.)
            && state.grid.matching(params, &state.search) != state.grid.matching(params, &value)
        {
            state.scroll.set_offset(Default::default());
        }
        state.search = value;
    }

    pub(crate) fn render_debugger(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let label = self.t("searchParameters");
        let (search, input) = self.text_input(
            "search",
            self.debugger.search.clone(),
            (&label, &label),
            TextBinding::Live(Self::update_search),
            window,
            cx,
        );
        let focus = motion::progress(
            "search",
            "focus",
            self.field_focused("search"),
            motion::LABEL,
            window,
            cx,
        );
        let state = &mut self.debugger;
        let matches = state
            .grid
            .matching(&self.snap.views.debugger.params, &state.search);
        let body = stack().gap(px(PANEL_GAP)).child(
            panel()
                .border_color(motion::mix(theme::TABLE_BORDER, theme::PRIMARY, focus))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    input.update(cx, |field, cx| field.focus(window, cx));
                })
                .child(
                    box_row()
                        .px_3()
                        .gap(px(10.))
                        .h(px(SEARCH_HEIGHT))
                        .child(icon("search", 20.))
                        .child(search.min_w_0().flex_1())
                        .child(div().text_color(rgb(theme::VERSION)).child(format!(
                            "{} / {}",
                            matches.len(),
                            self.snap.views.debugger.params.len()
                        ))),
                ),
        );
        if matches.is_empty() {
            let msg = if self.snap.views.debugger.params.is_empty() {
                format!("{}\n{}", self.t("noData"), self.t("connecting"))
            } else {
                self.t("noMatchingParameters")
            };
            return body.child(
                panel()
                    .py_8()
                    .text_center()
                    .text_color(rgb(theme::VERSION))
                    .child(msg),
            );
        }

        body.child(state.grid.render(&state.scroll, window, cx))
    }
}

#[cfg(test)]
mod tests;
