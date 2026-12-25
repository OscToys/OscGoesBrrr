use super::*;
use gpui::{TestAppContext, size};

use crate::ui::test_desktop;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[gpui::test]
fn copy_uses_the_unwrapped_parameter_and_value(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let name = "LongParameter/".repeat(10);
    let value = "long-value".repeat(12);
    cx.simulate_resize(size(px(790.), px(740.)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.show_debugger();
            app.snap.views.debugger.params = vec![(name.clone(), json!(value))].into();
            cx.notify();
        });
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    let clipboard = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };
    let key = cx.debug_bounds("copy-name-0").unwrap().center();
    let data = cx.debug_bounds("copy-value-0").unwrap().center();
    assert!(key.y < data.y);
    cx.simulate_click(key, Default::default());
    assert_eq!(clipboard(cx).as_ref(), Some(&name));
    cx.update(|window, cx| {
        window.focus_next(cx);
        window.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    assert_eq!(clipboard(cx).as_ref(), Some(&value));
    cx.simulate_click(key, Default::default());
    cx.simulate_click(data, Default::default());
    assert_eq!(clipboard(cx).as_ref(), Some(&value));
}

#[gpui::test]
fn debugger_hover_invalidates_on_entry_row_change_and_exit(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.show_debugger();
            app.snap.views.debugger.params =
                (0..100).map(|i| (format!("Row{i}"), json!(i))).collect();
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    let count = Rc::new(Cell::new(0));
    let watch = count.clone();
    let _subscription =
        cx.update(|_, cx| cx.observe(&view, move |_, _| watch.set(watch.get() + 1)));
    for (x, y) in [(370., 130.), (370., 165.), (750., 165.), (221., 165.)] {
        let before = count.get();
        cx.simulate_mouse_move(gpui::point(px(x), px(y)), None, Default::default());
        assert!(count.get() > before, "hover at {x}, {y} needs a repaint");
    }
}

#[gpui::test]
fn wheel_scroll_animates_and_reverses(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point};
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    let scroll = cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.show_debugger();
            app.snap.views.debugger.params =
                (0..300).map(|i| (format!("Row{i}"), json!(i))).collect();
            cx.notify();
        });
        window.draw(cx).clear(cx);
        view.read(cx).debugger.scroll.clone()
    });
    let wheel = |y| ScrollEvent {
        position: point(px(300.), px(180.)),
        delta: ScrollDelta::Lines(point(0., y)),
        ..Default::default()
    };
    let frame = |cx: &mut gpui::VisualTestContext, ms| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        scroll.offset().y
    };
    frame(cx, 0);
    cx.simulate_event(wheel(-3.));
    let start = frame(cx, 0);
    let middle = frame(cx, 45);
    let end = frame(cx, 160);
    assert!(start > middle && middle > end, "{start} {middle} {end}");
    // Wheel messages can arrive just before each draw. Retargeting must
    // preserve the progress made since the previous displayed frame.
    let mut previous = end;
    cx.simulate_event(wheel(-3.));
    for _ in 0..6 {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.simulate_event(wheel(-3.));
        let next = frame(cx, 0);
        assert!(next < previous, "stalled at {next} after {previous}");
        previous = next;
    }
    frame(cx, 200);
    cx.simulate_event(wheel(-3.));
    let down = frame(cx, 45);
    cx.simulate_event(wheel(3.));
    let up = frame(cx, 45);
    assert!(down < end && up > down);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_event(wheel(-3.));
    let immediate = frame(cx, 0);
    assert_eq!(immediate, frame(cx, 200));
}

#[gpui::test]
fn debugger_search_label_focuses_and_escape_clears_in_place(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        window.activate_window();
        view.update(cx, |app, cx| {
            app.show_debugger();
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    for x in [320., 258., 967.] {
        cx.simulate_click(gpui::point(px(x), px(80.)), Default::default());
        cx.simulate_input("abc");
        cx.simulate_keystrokes("enter");
        cx.update(|_, cx| {
            assert_eq!(view.read(cx).debugger.search, "abc");
            assert!(view.read(cx).field_focused("search"), "enter at {x}");
        });
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            assert!(view.read(cx).debugger.search.is_empty());
            assert!(view.read(cx).field_focused("search"), "escape at {x}");
            window.blur(cx);
        });
    }
}

#[gpui::test]
fn typing_with_one_debugger_match_keeps_the_row_still(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.show_debugger();
            app.snap.views.debugger.params = vec![
                ("Alpha".into(), json!("A long wrapped value ".repeat(4))),
                ("Beta".into(), json!(false)),
            ]
            .into();
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    let at = gpui::point(px(320.), px(80.));
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Default::default());
    let mut previous = None;
    for c in ["al", "p", "h", "a"] {
        cx.simulate_input(c);
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.draw(cx).clear(cx);
            });
            let row = cx.debug_bounds("parameter-0").unwrap();
            assert_eq!(row.top(), px(116.), "{c} {row:?}");
            assert_eq!(*previous.get_or_insert(row), row);
            cx.update(|_, cx| {
                let scroll = &view.read(cx).debugger.scroll;
                assert_eq!(
                    scroll.bounds(),
                    gpui::Bounds::new(row.origin, gpui::size(px(770.), row.size.height))
                );
                assert_eq!(scroll.max_offset().y, px(0.));
            });
        }
    }
    cx.update(|_, cx| assert_eq!(view.read(cx).debugger.search, "alpha"));
}

#[gpui::test]
fn resize_large_debugger(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.show_debugger();
            app.snap.views.debugger.params = (0..1500)
                .map(|i| (format!("Example/Parameter/{i:04}"), json!(i)))
                .collect();
            Arc::make_mut(&mut app.snap.views.debugger.params)[1499].1 =
                json!("Wrapped value ".repeat(9));
            cx.notify();
        });
    });
    let start = Instant::now();
    for step in 0..20 {
        cx.simulate_resize(size(px(700. + step as f32 * 38.), px(600.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    println!("20 debugger resizes in {:?}", start.elapsed());
    let scroll = cx.update(|_, cx| view.read(cx).debugger.scroll.clone());
    let bounds = scroll.bounds();
    let start = gpui::point(bounds.right() + px(4.), bounds.top() + px(12.));
    let end = gpui::point(start.x, bounds.bottom() - px(2.));
    cx.simulate_mouse_move(start, None, Default::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    let extent = scroll.max_offset().y;
    for fraction in [0.25, 0.5, 0.75, 0.25] {
        let pos = gpui::point(start.x, bounds.top() + bounds.size.height * fraction);
        cx.simulate_mouse_move(pos, MouseButton::Left, Default::default());
        cx.executor().advance_clock(Duration::from_millis(25));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        let actual = f32::from(-scroll.offset().y) / f32::from(extent);
        assert!(
            (actual - fraction).abs() < 0.06,
            "{actual} instead of {fraction}"
        );
        assert_eq!(scroll.max_offset().y, extent);
    }
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    for ms in [0, 16, 100, 500] {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        let last = cx.debug_bounds("parameter-1499").unwrap();
        assert!(
            (last.bottom() - bounds.bottom()).abs() <= px(1.),
            "{bounds:?} {last:?}"
        );
        assert_eq!(-scroll.offset().y, scroll.max_offset().y);
    }
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.update_search("example".into());
            assert_eq!(-app.debugger.scroll.offset().y, extent);
            app.update_search("1499".into());
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    assert_eq!(scroll.max_offset().y, px(0.));
    assert_eq!(scroll.offset().y, px(0.));
}
