use super::*;

use gpui::relative;
use gpui_component::slider::SliderState;
use gpui_kit::base::slider::{Slider, SliderIndicator, SliderThumb, SliderTrack};

pub fn percentage(fraction: f64) -> String {
    let value = (fraction * 100_000.).round() / 1000.;
    format!("{value}%")
}

// Use the kit's keyboard, drag, touch and accessibility handling with the
// same thumb size and floating percentage as the desktop Material slider.
pub fn percent_slider(
    id: &str,
    label: String,
    value: String,
    state: &Entity<SliderState>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let focus = window
        .use_keyed_state(("slider-focus", state.entity_id()), cx, |_, cx| {
            cx.focus_handle().tab_index(0).tab_stop(true)
        })
        .read(cx)
        .clone();
    let slider = state.read(cx);
    let fraction = relative(slider.value().end() / slider.max_value());
    let active =
        focus.is_focused(window) && (window.last_input_was_keyboard() || cx.has_active_drag());
    let hover = motion::Hover::new(id, motion::FAST, window, cx);
    let amount = hover.amount.max(motion::progress(
        id,
        "slider-active",
        active,
        motion::FAST,
        window,
        cx,
    ));
    let thumb = SliderThumb::new(state)
        .absolute()
        .left(fraction)
        .ml(px(-10.))
        .top(px(-8.))
        .size(px(20.))
        .rounded_full()
        .bg(rgb(theme::PRIMARY))
        .shadow_sm()
        .when(amount > 0., |d| {
            d.child(
                div()
                    .absolute()
                    .inset(px(-8. * amount))
                    .rounded_full()
                    .bg(rgb(theme::PRIMARY).opacity(0.16 * amount)),
            )
            .child(
                box_row()
                    .absolute()
                    .top(px(-34.))
                    .left(px(-30.))
                    .w(px(80.))
                    .justify_center()
                    .opacity(amount)
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .bg(rgb(theme::BUTTON_BORDER))
                            .rounded(px(theme::RADIUS))
                            .child(value),
                    ),
            )
        });
    let bar = SliderIndicator::new(state)
        .relative()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(rgb(theme::PRIMARY).opacity(0.38))
        .child(
            div()
                .absolute()
                .top(px(-1.))
                .h(px(6.))
                .w(fraction)
                .rounded_full()
                .bg(rgb(theme::PRIMARY)),
        )
        .child(hover.bind(thumb));
    let track = SliderTrack::new(state)
        .flex()
        .items_center()
        .w_full()
        .h(px(34.))
        .cursor_pointer()
        .child(bar);
    box_row().h(px(38.)).px(px(24.)).pb(px(6.)).child(
        Slider::new(state)
            .track_focus(&focus)
            .accessibility_label(label)
            .w_full()
            .child(track),
    )
}

#[test]
fn percentage_matches_the_settings_display() {
    assert_eq!(percentage(0.29), "29%");
    assert_eq!(percentage(0.123456), "12.346%");
    assert_eq!(percentage(1.0101), "101.01%");
    assert_eq!(percentage(10.), "1000%");
}

#[cfg(test)]
#[gpui::test]
fn slider_responds_to_clicks_dragging_and_keys(cx: &mut gpui::TestAppContext) {
    use gpui::{MouseButton, point};

    struct View(Entity<SliderState>);

    impl Render for View {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let value = self.0.read(cx).value().end();
            div().w(px(248.)).pt(px(60.)).child(percent_slider(
                "test",
                "Level".into(),
                format!("{value}%"),
                &self.0,
                window,
                cx,
            ))
        }
    }

    cx.update(gpui_kit::init);
    let (view, cx) =
        cx.add_window_view(|_, cx| View(cx.new(|_| SliderState::new().min(0.).max(100.).step(1.))));
    cx.update(|window, cx| {
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    let at = |x| point(px(x), px(76.));
    let value = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.read(cx).0.read(cx).value().end()
        })
    };
    cx.simulate_click(at(124.), Default::default());
    assert_eq!(value(cx), 50.);
    cx.simulate_mouse_down(at(124.), MouseButton::Left, Default::default());
    cx.simulate_mouse_move(at(145.), MouseButton::Left, Default::default());
    cx.simulate_mouse_move(at(174.), MouseButton::Left, Default::default());
    cx.simulate_mouse_up(at(174.), MouseButton::Left, Default::default());
    assert_eq!(value(cx), 75.);
    cx.simulate_keystrokes("right");
    assert_eq!(value(cx), 76.);
}
