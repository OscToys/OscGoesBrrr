use super::*;

use gpui_component::ActiveTheme;
pub fn row() -> Div {
    div().flex().flex_row().items_center().flex_wrap().gap_2()
}

pub fn column() -> Div {
    div().flex().flex_col().gap_2().w_full().flex_none()
}

pub fn panel(cx: &App) -> Div {
    column()
        .p_4()
        .gap_3()
        .rounded_lg()
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
}

pub fn box_row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .gap(px(8.))
}

pub fn stack() -> Div {
    div().flex().flex_col().flex_none().w_full()
}

pub fn inner() -> Div {
    stack().p(px(theme::GUTTER)).gap(px(12.))
}

pub fn small(s: String) -> Div {
    div()
        .text_size(px(10.4))
        .line_height(px(12.))
        .text_color(rgb(theme::SECONDARY_TEXT))
        .truncate()
        .child(s)
}

pub fn titled_text(id: &'static str, text: String) -> Stateful<Div> {
    let text = SharedString::from(text);
    div()
        .id(id)
        .truncate()
        .child(text.clone())
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(text.clone()).build(window, cx)
        })
}
