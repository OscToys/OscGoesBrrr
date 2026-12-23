use super::*;
use gpui::{TestAppContext, size};

#[gpui::test]
fn first_log_drag_survives_window_activation_and_new_lines(cx: &mut TestAppContext) {
    use gpui::point;
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    let log = cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.page = Page::Logs;
            app.state.lock().unwrap().log("Incoming data");
            app.poll(cx);
        });
        window.draw(cx).clear(cx);
        window.simulate_next_frame(cx);
        window.draw(cx).clear(cx);
        view.read(cx).logs.text.clone().unwrap()
    });
    cx.deactivate_window();
    let start = point(px(268.), px(130.));
    let end = point(px(387.), px(130.));
    cx.update(|window, cx| {
        // A background update may be pending while the inactive window
        // still shows the previous frame.
        view.update(cx, |app, cx| {
            app.state.lock().unwrap().log("Before activation");
            app.poll(cx);
        });
        window.dispatch_event(
            gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                position: start,
                button: MouseButton::Left,
                click_count: 1,
                first_mouse: true,
                ..Default::default()
            }),
            cx,
        );
        window.activate_window();
        view.update(cx, |app, cx| {
            assert!(app.logs.paused);
            app.state.lock().unwrap().log("Next message");
            app.poll(cx);
        });
        window.draw(cx).clear(cx);
    });
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    cx.update(|_, cx| {
        assert_eq!(view.read(cx).logs.text.as_ref(), Some(&log));
        assert!(!log.read(cx).selected_range().is_empty());
    });
}

#[gpui::test]
fn selecting_logs_with_the_keyboard_pauses_live_updates(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let log = cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.page = Page::Logs;
            app.state.lock().unwrap().log("First line");
            app.poll(cx);
        });
        window.draw(cx).clear(cx);
        let log = view.read(cx).logs.text.clone().unwrap();
        log.update(cx, |text, cx| text.focus(window, cx));
        window.draw(cx).clear(cx);
        log
    });
    cx.update(|_, cx| assert!(!view.read(cx).logs.paused));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    cx.update(|window, cx| {
        let selected = log.read(cx).selected_range();
        assert!(!selected.is_empty());
        view.update(cx, |app, cx| {
            assert!(app.logs.paused);
            app.state.lock().unwrap().log("Second line");
            app.poll(cx);
        });
        window.draw(cx).clear(cx);
        assert_eq!(log.read(cx).selected_range(), selected);
        assert!(view.read(cx).snap.logs.ends_with("First line"));
    });
}

#[gpui::test]
fn live_logs_pause_only_when_scrolling_away_from_bottom(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point};
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.page = Page::Logs;
            for _ in 0..100 {
                app.state.lock().unwrap().log("Incoming data");
            }
            app.poll(cx);
        });
        window.draw(cx).clear(cx);
        window.simulate_next_frame(cx);
        window.draw(cx).clear(cx);
    });
    let wheel = |y| ScrollEvent {
        position: point(px(300.), px(180.)),
        delta: ScrollDelta::Lines(point(0., y)),
        ..Default::default()
    };
    cx.simulate_event(wheel(-3.));
    cx.update(|_, cx| assert!(!view.read(cx).logs.paused));
    cx.simulate_event(wheel(3.));
    cx.update(|_, cx| assert!(view.read(cx).logs.paused));
}
