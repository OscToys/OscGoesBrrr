use super::*;
use gpui::{HitboxBehavior, MouseDownEvent, Pixels, ScrollEvent, ScrollHandle};
use gpui_component::input::TextareaState;
use std::time::Instant;

// Middle-click latches scrolling until the next press. Holding the button
// and dragging past the neutral area scrolls only until button release.
struct Pan {
    anchor: gpui::Point<Pixels>,
    cursor: Pixels,
    dragged: bool,
    last_frame: Instant,
    _keys: gpui::Subscription,
}

const NEUTRAL: f32 = 8.;

fn pan_marker(origin: gpui::Point<Pixels>) -> impl IntoElement {
    let marker = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded_full()
        .bg(rgb(0xf6f6f6))
        .text_color(rgb(0x292929))
        .border_1()
        .border_color(rgb(0x444444))
        .shadow_md()
        .text_size(px(8.))
        .line_height(px(8.))
        .child("▲")
        .child(
            div()
                .my(px(1.))
                .size(px(4.))
                .rounded_full()
                .bg(rgb(0x292929)),
        )
        .child("▼");
    gpui::deferred(
        gpui::anchored()
            .position(origin - gpui::point(px(14.), px(14.)))
            .snap_to_window()
            .child(marker),
    )
}

#[derive(Clone)]
pub enum Wheel {
    Scroll(ScrollHandle),
    VirtualList(gpui_component::VirtualListScrollHandle),
    Textarea(Entity<TextareaState>),
}

struct Glide {
    start: Instant,
    from: Pixels,
    to: Pixels,
    last: Pixels,
}

#[derive(Default)]
enum Motion {
    #[default]
    Idle,
    Glide(Glide),
    Pan(Pan),
}

impl Glide {
    fn advance(&mut self, offset: Pixels, min: Pixels, now: Instant) -> Option<Pixels> {
        // A drag or an external jump supersedes this animation.
        if (self.last - offset).abs() > px(1.) {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32();
        let t = (elapsed / 0.16).min(1.);
        let target = self.to.clamp(min, px(0.));
        self.last = (target + (self.from - target) * (1. - t).powi(3)).clamp(min, px(0.));
        Some(self.last)
    }
}

impl Pan {
    fn start(position: gpui::Point<Pixels>, cx: &mut gpui::Context<Motion>) -> Self {
        let weak = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            let _ = weak.update(cx, |state, cx| {
                *state = Motion::Idle;
                cx.notify();
            });
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
            }
        });
        Self {
            anchor: position,
            cursor: position.y,
            dragged: false,
            last_frame: cx.background_executor().now(),
            _keys: keys,
        }
    }

    fn move_to(&mut self, event: &gpui::MouseMoveEvent) {
        self.cursor = event.position.y;
        if (self.cursor - self.anchor.y).abs() > px(NEUTRAL) {
            self.dragged |= event.pressed_button == Some(gpui::MouseButton::Middle);
        }
    }

    fn advance(&mut self, offset: Pixels, min: Pixels, now: Instant) -> Pixels {
        let dt = now
            .saturating_duration_since(self.last_frame)
            .as_secs_f32()
            .min(0.05);
        self.last_frame = now;
        let distance = f32::from(self.cursor - self.anchor.y);
        let speed = (distance.abs() - NEUTRAL).max(0.).powf(1.35) * 2.5;
        (offset - px(speed * distance.signum() * dt)).clamp(min, px(0.))
    }
}

impl Motion {
    fn advance(
        &mut self,
        target: &Wheel,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<gpui::Point<Pixels>> {
        let (offset, min) = target.range(cx);
        if min >= px(0.) {
            *self = Self::Idle;
        }
        let now = cx.background_executor().now();
        match self {
            Self::Idle => None,
            Self::Glide(glide) => {
                if let Some(y) = glide.advance(offset, min, now) {
                    target.set(y, cx);
                    if y != glide.to.clamp(min, px(0.)) {
                        window.request_animation_frame();
                        return None;
                    }
                }
                *self = Self::Idle;
                None
            }
            Self::Pan(pan) => {
                let y = pan.advance(offset, min, now);
                if y != offset {
                    target.set(y, cx);
                }
                let distance = pan.cursor - pan.anchor.y;
                if (distance > px(NEUTRAL) && y > min) || (distance < px(-NEUTRAL) && y < px(0.)) {
                    window.request_animation_frame();
                }
                Some(pan.anchor)
            }
        }
    }

    fn scroll(
        &mut self,
        event: &ScrollEvent,
        from: Pixels,
        min: Pixels,
        cx: &mut gpui::Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(32.)).y;
        // Touchpads and touch already supply continuous motion.
        if event.delta.precise() || cx.reduce_motion() {
            *self = Self::Idle;
            cx.notify();
            return;
        }
        if delta == px(0.) {
            return;
        }
        // A fast wheel can retarget the glide before every draw. Sample
        // elapsed motion first so those events don't keep restarting at t=0.
        // Reversing direction discards the outstanding travel immediately.
        let now = cx.background_executor().now();
        let mut origin = from;
        let mut target = from;
        if let Self::Glide(glide) = self
            && (glide.to > from) == (delta > px(0.))
            && let Some(progress) = glide.advance(from, min, now)
        {
            origin = progress;
            target = glide.to;
        }
        let to = (target + delta).clamp(min, px(0.));
        *self = if to == from {
            Self::Idle
        } else {
            cx.stop_propagation();
            Self::Glide(Glide {
                start: now,
                from: origin,
                to,
                last: from,
            })
        };
        cx.notify();
    }
}

impl Wheel {
    // Offsets are negative below the top. Read the live bounds because a
    // resize or a filter change can shorten the content during a glide.
    fn range(&self, cx: &App) -> (Pixels, Pixels) {
        match self {
            Self::Scroll(handle) => (handle.offset().y, -handle.max_offset().y),
            Self::VirtualList(list) => (list.offset().y, -list.max_offset().y),
            Self::Textarea(log) => {
                let text = log.read(cx);
                (
                    text.scroll_offset().y,
                    (text.input_bounds().size.height - px(text.content_height_f64() as f32))
                        .min(px(0.)),
                )
            }
        }
    }

    fn set(&self, y: Pixels, cx: &mut App) {
        let offset = gpui::point(px(0.), y);
        match self {
            Self::Scroll(handle) => handle.set_offset(offset),
            Self::VirtualList(list) => list.set_offset(offset),
            Self::Textarea(log) => log.update(cx, |text, cx| text.set_scroll_offset(offset, cx)),
        }
    }

    fn bind(
        self,
        state: Entity<Motion>,
        hit: gpui::HitboxId,
        window: &mut Window,
        on_scroll_up: impl Fn(&mut App) + 'static,
    ) {
        let press = state.clone();
        let target = self.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if !phase.capture() {
                return;
            }
            press.update(cx, |motion, cx| {
                let was_panning = matches!(motion, Motion::Pan(_));
                *motion = Motion::Idle;
                if was_panning {
                    cx.notify();
                    cx.stop_propagation();
                } else if event.button == gpui::MouseButton::Middle
                    && hit.should_handle_scroll(window)
                    && target.range(cx).1 < px(0.)
                {
                    *motion = Motion::Pan(Pan::start(event.position, cx));
                    cx.notify();
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
        });

        let moving = state.clone();
        let target = self.clone();
        let up = std::rc::Rc::new(on_scroll_up);
        let pan_up = up.clone();
        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
            if !phase.capture() || !matches!(moving.read(cx), Motion::Pan(_)) {
                return;
            }
            moving.update(cx, |motion, cx| {
                let Motion::Pan(pan) = motion else { return };
                pan.move_to(event);
                if pan.cursor - pan.anchor.y < px(-NEUTRAL) && target.range(cx).0 < px(0.) {
                    pan_up(cx);
                }
                cx.notify();
            });
        });
        let release = state.clone();
        window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
            if phase.capture() && event.button == gpui::MouseButton::Middle {
                release.update(cx, |motion, cx| {
                    if matches!(motion, Motion::Pan(pan) if pan.dragged) {
                        *motion = Motion::Idle;
                        cx.notify();
                    }
                });
            }
        });
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if !phase.capture() || !hit.should_handle_scroll(window) {
                return;
            }
            let (from, min) = self.range(cx);
            if event.delta.pixel_delta(px(32.)).y > px(0.) && from < px(0.) {
                up(cx);
            }
            state.update(cx, |motion, cx| motion.scroll(event, from, min, cx));
        });
    }

    pub fn layer(
        self,
        key: &'static str,
        window: &mut Window,
        cx: &mut App,
        on_scroll_up: impl Fn(&mut App) + 'static,
    ) -> gpui::AnyElement {
        let state = window.use_keyed_state(key, cx, |window, cx| {
            cx.observe_window_activation(window, |motion, window, cx| {
                if !window.is_window_active() && !matches!(motion, Motion::Idle) {
                    *motion = Motion::Idle;
                    cx.notify();
                }
            })
            .detach();
            Motion::Idle
        });
        let marker = state.update(cx, |motion, cx| motion.advance(&self, window, cx));
        let layer = gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                if marker.is_some() {
                    window.set_window_cursor_style(gpui::CursorStyle::ResizeUpDown);
                }
                self.bind(state, hitbox.id, window, on_scroll_up);
            },
        )
        .absolute()
        .inset_0();
        div()
            .absolute()
            .inset_0()
            .child(layer)
            .when_some(marker, |d, origin| d.child(pan_marker(origin)))
            .into_any_element()
    }
}
