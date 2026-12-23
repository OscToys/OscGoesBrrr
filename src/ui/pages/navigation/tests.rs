use super::*;
use gpui::{TestAppContext, size};

#[gpui::test]
fn navigation_refreshes_each_page_and_preserves_the_debugger_filter(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        view.update(cx, |app, _| {
            app.update_search("alpha".into());
            let mut state = app.state.lock().unwrap();
            state.log("Before");
            state.outputs.intiface.uri = Some("ws://test".into());
        });
        window.draw(cx).clear(cx);
    });
    let click = |cx: &mut gpui::VisualTestContext, y| {
        cx.simulate_click(gpui::point(px(90.), px(y)), Default::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    click(cx, 109.);
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            assert_eq!(app.page, Page::Logs);
            assert!(app.snap.logs.ends_with("Before"));
            app.logs.paused = true;
            app.state.lock().unwrap().log("After");
        });
    });
    click(cx, 151.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.page, Page::AvatarDebugger);
        assert_eq!(app.debugger.search, "alpha");
        assert!(app.snap.logs.is_empty() && app.logs.text.is_none());
    });
    click(cx, 109.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.logs.paused && app.snap.logs.ends_with("After"));
    });
    click(cx, 67.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.page, Page::Home);
        assert_eq!(app.snap.views.intiface.uri.as_deref(), Some("ws://test"));
    });
}

#[gpui::test]
fn language_menu_keeps_arrow_keys_inside_and_restores_focus(cx: &mut TestAppContext) {
    let (_dir, app, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    cx.simulate_click(gpui::point(px(85.), px(750.)), Default::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("down up escape");
    cx.update(|window, cx| {
        assert!(!app.read(cx).open.contains("language"));
        window.draw(cx).clear(cx);
    });
    let enter = |cx: &mut gpui::VisualTestContext| {
        cx.simulate_keystrokes("enter");
        cx.update(|window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent {
                    keystroke: gpui::Keystroke::parse("enter").unwrap(),
                }),
                cx,
            );
            window.draw(cx).clear(cx);
        });
    };
    enter(cx);
    cx.update(|_, cx| assert!(app.read(cx).open.contains("language")));
    cx.simulate_keystrokes("down up");
    enter(cx);
    cx.update(|_, cx| {
        assert_eq!(app.read(cx).language, "ja");
        assert!(!app.read(cx).open.contains("language"));
    });
}
