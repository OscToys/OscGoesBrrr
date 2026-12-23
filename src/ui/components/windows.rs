use super::*;
use gpui::WindowControlArea;

// Keep Windows in charge of drag, snap, restore and close hit testing.
// Chromium reserves 137 logical pixels for the three caption buttons.
pub fn title_bar(banner: gpui::Img, window: &mut Window, cx: &mut App) -> Div {
    let maximize = if window.is_maximized() {
        "\u{e923}"
    } else {
        "\u{e922}"
    };
    let mut title = box_row()
        .h(px(theme::TITLE_BAR_HEIGHT))
        .gap_0()
        .bg(rgb(theme::CHROME))
        .border_b_1()
        .border_color(rgb(theme::DIVIDER))
        .child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
                .child(banner),
        );
    for (id, area, glyph, width) in [
        ("minimize", WindowControlArea::Min, "\u{e921}", 45.),
        ("maximize", WindowControlArea::Max, maximize, 46.),
        ("close", WindowControlArea::Close, "\u{e8bb}", 46.),
    ] {
        let hover = motion::Hover::new(id, 120, window, cx);
        let color = if id == "close" { 0xe81123 } else { 0x292929 };
        let control = box_row()
            .id(id)
            .window_control_area(area)
            .w(px(width))
            .h_full()
            .justify_center()
            .font_family("Segoe MDL2 Assets")
            .text_size(px(10.))
            .line_height(px(10.))
            .bg(motion::mix(theme::CHROME, color, hover.amount))
            .child(glyph);
        title = title.child(hover.bind(control));
    }
    title
}
