use super::*;

use gpui::{MouseButton, Pixels, Rgba};
use gpui_kit::base::{Easing, Transition, transition};
use std::time::{Duration, Instant};

pub const FAST: u64 = 150;
pub const LABEL: u64 = 200;
pub const BUTTON: u64 = 250;
const ENTER: u64 = 225;
pub const EXIT: u64 = 195;
const RIPPLE: Duration = Duration::from_millis(550);

fn easing() -> Easing {
    Easing::CubicBezier {
        x1: 0.4,
        y1: 0.,
        x2: 0.2,
        y2: 1.,
    }
}

fn timing(millis: u64) -> Transition {
    Transition::new(Duration::from_millis(millis)).easing(easing())
}

pub fn progress(
    id: &str,
    channel: &'static str,
    active: bool,
    millis: u64,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    transition(
        (SharedString::from(id.to_owned()), channel),
        if active { 1. } else { 0. },
        timing(millis),
        window,
        cx,
    )
}

// Finish before the next 15 Hz device sample. Round targets first so noise
// smaller than a displayed percentage point doesn't keep requesting frames.
pub fn meter_percent(id: &str, level: f64, window: &mut Window, cx: &mut App) -> u32 {
    let target = (level.max(0.) * 100.).round() as f32;
    transition(
        (SharedString::from(id.to_owned()), "meter"),
        target,
        Transition::new(Duration::from_millis(50)).easing(Easing::Linear),
        window,
        cx,
    )
    .round() as u32
}

pub fn fade(id: &'static str, visible: bool, window: &mut Window, cx: &mut App) -> f32 {
    gpui_kit::base::Presence::new(id, visible)
        .transition(timing(if visible { ENTER } else { EXIT }))
        .sample(window, cx)
        .progress
}

pub fn mix(off: u32, on: u32, amount: f32) -> Rgba {
    rgb(off).blend(rgb(on).opacity(amount))
}

pub struct Hover {
    state: Entity<bool>,
    pub amount: f32,
}

impl Hover {
    pub fn new(id: &str, duration: u64, window: &mut Window, cx: &mut App) -> Self {
        let state = window.use_keyed_state(format!("over-{id}"), cx, |_, _| false);
        let amount = progress(id, "hover", *state.read(cx), duration, window, cx);
        Self { state, amount }
    }

    pub fn bind<T: gpui::StatefulInteractiveElement>(self, element: T) -> T {
        element.on_hover(move |over, _, cx| {
            self.state.update(cx, |value, cx| {
                *value = *over;
                cx.notify();
            });
        })
    }
}

struct Ripple {
    origin: gpui::Point<Pixels>,
    start: Instant,
    release: Option<Instant>,
}

impl Ripple {
    fn sample(&self, now: Instant) -> (f32, f32) {
        let fraction =
            |t| (now.saturating_duration_since(t).as_secs_f32() / RIPPLE.as_secs_f32()).min(1.);
        let radius = easing().sample(fraction(self.start));
        let fade = self.release.map_or(0., |t| easing().sample(fraction(t)));
        (radius, (0.1 + 0.2 * radius) * (1. - fade))
    }
}

/// A press expands from the pointer and stays visible until release.
/// Round controls use a centered ripple confined to their own circle.
pub fn ripple(
    id: &str,
    button: Stateful<Div>,
    color: u32,
    backdrop: Option<u32>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    if cx.reduce_motion() {
        return button;
    }
    let state = window.use_keyed_state(format!("ink-{id}"), cx, |window, cx| {
        cx.observe_window_activation(window, |press: &mut Option<Ripple>, window, cx| {
            if !window.is_window_active() && press.take().is_some() {
                cx.notify();
            }
        })
        .detach();
        None::<Ripple>
    });
    let down = state.clone();
    let up = state.clone();
    let release = move |_: &gpui::MouseUpEvent, _: &mut Window, cx: &mut App| {
        if up
            .read(cx)
            .as_ref()
            .is_some_and(|press| press.release.is_none())
        {
            up.update(cx, |press, cx| {
                if let Some(press) = press {
                    press.release = Some(cx.background_executor().now());
                    cx.notify();
                }
            });
        }
    };
    let button = button
        .on_mouse_down(MouseButton::Left, move |event, _, cx| {
            down.update(cx, |press, cx| {
                *press = Some(Ripple {
                    origin: event.position,
                    start: cx.background_executor().now(),
                    release: None,
                });
                cx.notify();
            });
        })
        .on_mouse_up(MouseButton::Left, release.clone())
        .on_mouse_up_out(MouseButton::Left, release);
    let Some(press) = state.read(cx) else {
        return button;
    };
    let (size, opacity) = press.sample(cx.background_executor().now());
    if opacity <= 0. {
        return button;
    }
    if size < 1. || press.release.is_some() {
        window.request_animation_frame();
    }
    let origin = press.origin;
    let overlay = gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (center, radius) = if backdrop.is_some() {
                let x = (origin.x - bounds.left()).max(bounds.right() - origin.x);
                let y = (origin.y - bounds.top()).max(bounds.bottom() - origin.y);
                (origin, px(f32::from(x).hypot(f32::from(y))) * size)
            } else {
                (
                    bounds.center(),
                    bounds.size.width.min(bounds.size.height) * size * 0.5,
                )
            };
            let area = gpui::Bounds::new(
                gpui::point(center.x - radius, center.y - radius),
                gpui::size(radius * 2., radius * 2.),
            );
            window.paint_quad(gpui::fill(area, rgb(color).opacity(opacity)).corner_radii(radius));
        },
    )
    .absolute()
    .inset_0();
    button
        .child(overlay)
        .when_some(backdrop, |d, bg| d.rounded_clip(bg))
}

#[test]
fn ripple_grows_holds_and_fades_from_release() {
    let start = Instant::now();
    let mut press = Ripple {
        start,
        origin: Default::default(),
        release: None,
    };
    let (size, opacity) = press.sample(start + RIPPLE / 4);
    assert!(size > 0. && size < 1.);
    assert!(opacity > 0.1 && opacity < 0.3);
    let release = start + RIPPLE * 2;
    let held = press.sample(release);
    assert_eq!(held, (1., 0.3));
    press.release = Some(release);
    assert_eq!(press.sample(release), held);
    let fading = press.sample(release + RIPPLE / 2);
    assert!(fading.1 > 0. && fading.1 < held.1);
    assert_eq!(press.sample(release + RIPPLE).1, 0.);
}

#[cfg(test)]
#[gpui::test]
fn meter_tracks_each_sample_and_respects_reduced_motion(cx: &mut gpui::TestAppContext) {
    #[derive(Default)]
    struct Meter {
        target: f64,
        percent: u32,
    }

    impl Render for Meter {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            self.percent = meter_percent("test", self.target, window, cx);
            div()
        }
    }

    let (meter, cx) = cx.add_window_view(|_, _| Meter::default());
    let frame = |cx: &mut gpui::VisualTestContext, elapsed, target| {
        cx.executor().advance_clock(Duration::from_millis(elapsed));
        cx.update(|window, cx| {
            meter.update(cx, |meter, _| meter.target = target);
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            meter.read(cx).percent
        })
    };
    assert_eq!(frame(cx, 0, 0.), 0);
    assert_eq!(frame(cx, 0, 1.), 0);
    assert_eq!(frame(cx, 25, 1.), 50);
    assert_eq!(frame(cx, 25, 1.), 100);
    assert_eq!(frame(cx, 16, 0.), 100);
    assert_eq!(frame(cx, 25, 0.), 50);
    assert_eq!(frame(cx, 25, 0.), 0);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    assert_eq!(frame(cx, 0, 1.256), 126);
    assert_eq!(frame(cx, 0, -1.), 0);
}

#[cfg(test)]
#[gpui::test]
fn hover_reverses_and_reduced_motion_snaps(cx: &mut gpui::TestAppContext) {
    struct Control(f32);

    impl Render for Control {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let hover = Hover::new("control", FAST, window, cx);
            self.0 = hover.amount;
            div()
                .size_full()
                .child(hover.bind(div().id("control").size(px(32.))))
        }
    }

    let (control, cx) = cx.add_window_view(|_, _| Control(0.));
    let frame = |cx: &mut gpui::VisualTestContext, ms| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            control.read(cx).0
        })
    };
    let move_to = |cx: &mut gpui::VisualTestContext, x| {
        cx.simulate_mouse_move(gpui::point(px(x), px(16.)), None, Default::default());
        frame(cx, 0)
    };
    frame(cx, 0);
    move_to(cx, 80.);
    frame(cx, FAST);
    assert_eq!(move_to(cx, 16.), 0.);
    let hovering = frame(cx, 60);
    assert!(hovering > 0. && hovering < 1.);
    assert_eq!(move_to(cx, 80.), hovering);
    assert!(frame(cx, 40) < hovering);
    assert_eq!(frame(cx, FAST), 0.);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    assert_eq!(move_to(cx, 16.), 1.);
    assert_eq!(move_to(cx, 80.), 0.);
}
