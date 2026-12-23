use super::*;

pub fn switch(
    id: String,
    on: bool,
    label: String,
    regular: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let position = motion::progress(&id, "switch", on, motion::FAST, window, cx);
    let selector = id.clone();
    let hover = motion::Hover::new(&id, motion::FAST, window, cx);
    let tint = if on { theme::PRIMARY } else { theme::THUMB };
    let halo = div()
        .id("halo")
        .absolute()
        .inset(px(-5.))
        .rounded_full()
        .bg(rgb(tint).opacity(0.12 * hover.amount));
    let halo = motion::ripple(&id, halo, tint, None, window, cx);
    let track = div()
        .relative()
        .w(px(if regular { 37. } else { 29. }))
        .h(px(if regular { 14. } else { 10. }))
        .rounded_full()
        .bg(motion::mix(theme::TRACK, theme::TRACK_ON, position))
        .child(
            div()
                .absolute()
                .top(px(-3.))
                .left(px(if regular { 17. } else { 13. } * position))
                .debug_selector(move || format!("thumb-{selector}"))
                .size(px(if regular { 20. } else { 16. }))
                .rounded_full()
                .bg(motion::mix(theme::THUMB, theme::PRIMARY, position))
                .child(halo),
        );
    let control = box_row()
        .id(SharedString::from(id))
        .when(regular, |d| {
            d.w_full().px(px(12.)).gap(px(9.)).min_h(px(38.))
        })
        .when(!regular, |d| d.h(px(24.)))
        .actionable()
        .role(gpui::Role::Switch)
        .aria_toggled(on.into())
        .child(track)
        .when(!label.is_empty(), |d| d.child(label));
    hover.bind(control)
}

pub fn switch_description(title: String, help: String) -> Div {
    stack()
        .flex_1()
        .min_w_0()
        .relative()
        .bottom(px(1.))
        .child(div().text_size(px(16.)).line_height(px(24.)).child(title))
        .child(
            div()
                .w_full()
                .whitespace_normal()
                .text_size(px(theme::CAPTION_SIZE))
                .line_height(px(20.))
                .child(help),
        )
}
