use super::*;
use gpui::{TestAppContext, size};

use crate::plugins::intiface::config::new_output;
use crate::plugins::vrchat::config::{PLUG, SOCKET};
use crate::ui::test_desktop;
use std::time::Duration;

#[gpui::test]
fn bulk_wait_does_not_report_missing_packets(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.snap.views.vrchat.query = QueryStatus::Connected {
                query_port: Some(9001),
                osc_port: Some(9000),
            };
            for locale in ["en", "ja"] {
                app.set_language(locale, cx);
                app.snap.views.vrchat.bulk = false;
                app.snap.views.vrchat.osc = OscStatus::WaitingForFirstPacket;
                let (first, reasons) = app.connection_notice().unwrap();
                assert_eq!(first, app.t("firstPacket"));
                assert!(reasons.contains(&app.t("oscOff")));
                assert_eq!(reasons.last(), Some(&app.t("queryIssue")));
                app.snap.views.vrchat.osc = OscStatus::Connected;
                let waiting = format!("{}: {}", app.t("bulk"), app.t("waiting"));
                assert_eq!(app.connection_notice(), Some((waiting, vec![])));
                app.snap.views.vrchat.bulk = true;
                assert!(app.connection_notice().is_none());
                let connected = app.snap.views.vrchat.query;
                for status in [
                    QueryStatus::Failed,
                    QueryStatus::NotFound,
                    QueryStatus::ScanFailed,
                ] {
                    app.snap.views.vrchat.query = status;
                    assert_eq!(
                        app.connection_notice(),
                        Some((app.t("queryUnavailable"), vec![]))
                    );
                }
                app.snap.views.vrchat.query = connected;
            }
        });
    });
}

#[gpui::test]
fn advanced_description_grows_the_header_at_narrow_widths(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|_, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            app.set_language("en", cx);
            app.expand_panels(&["vrchat", "advanced"]);
            cx.notify();
        });
    });
    let mut header_height = |width| {
        cx.simulate_resize(size(px(width), px(960.)));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        cx.debug_bounds("panel-advanced").unwrap().top()
            - cx.debug_bounds("panel-vrchat").unwrap().top()
    };
    let wide = header_height(1440.);
    assert!(header_height(700.) >= wide + px(19.));
    assert_eq!(header_height(1440.), wide);
}

#[gpui::test]
fn leaving_an_unchanged_filter_preserves_the_saved_identifier(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let mut output = new_output("intiface.0.0");
    output["links"][0]["filter"] = json!({"include":["Blue Zone"],"exclude":["Red Zone"]});
    cx.simulate_resize(size(px(1024.), px(1200.)));
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            app.change(|data| data["outputs"] = json!([output]), cx);
            app.expand_panels(&["/outputs/0", "/outputs/0/links/0"]);
            cx.notify();
        });
        window.draw(cx).clear(cx);
        window.activate_window();
    });
    let original = cx.update(|_, cx| view.read(cx).test_config().clone());
    for id in [
        "filter-/outputs/0/links/0/filter/include/0",
        "filter-/outputs/0/links/0/filter/exclude/0",
    ] {
        let pos = cx.debug_bounds(id).unwrap().center();
        cx.simulate_click(pos, Default::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).test_config(), &original));
}

#[gpui::test]
fn filter_autocomplete_accepts_keys_mouse_and_free_text(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let mut output = new_output("intiface.0.0");
    output["links"][0]["filter"] = json!({"include":[""],"exclude":[""]});
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.change(|data| data["outputs"] = json!([output]), cx);
            app.expand_panels(&["/outputs/0", "/outputs/0/links/0"]);
            app.snap.views.vrchat.zones = vec![
                (SOCKET.into(), "BlueSocket".into()),
                (PLUG.into(), " Blue ".into()),
                (PLUG.into(), "Blue".into()),
                (PLUG.into(), "Blueberry".into()),
                (PLUG.into(), "Green".into()),
            ];
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(350));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    };
    let value = |cx: &mut gpui::VisualTestContext, group: &str| {
        cx.update(|_, cx| {
            view.read(cx).test_config()["outputs"][0]["links"][0]["filter"][group][0].clone()
        })
    };
    draw(cx);
    draw(cx);
    cx.update(|window, _| window.activate_window());
    let include = cx
        .debug_bounds("filter-/outputs/0/links/0/filter/include/0")
        .unwrap()
        .center();
    let exclude = cx
        .debug_bounds("filter-/outputs/0/links/0/filter/exclude/0")
        .unwrap()
        .center();
    assert!(cx.debug_bounds("suggestion-list").is_none());
    cx.simulate_click(include, Default::default());
    draw(cx);
    assert!(cx.debug_bounds("suggestion-2").is_some());
    assert!(cx.debug_bounds("suggestion-3").is_none());
    cx.simulate_input("bL");
    draw(cx);
    assert!(cx.debug_bounds("suggestion-1").is_some());
    assert!(cx.debug_bounds("suggestion-2").is_none());
    cx.simulate_keystrokes("down down enter");
    draw(cx);
    assert_eq!(value(cx, "include"), "Blueberry");
    assert!(cx.debug_bounds("suggestion-list").is_none());
    cx.simulate_click(exclude, Default::default());
    draw(cx);
    let choice = cx.debug_bounds("suggestion-2").unwrap().center();
    cx.simulate_click(choice, Default::default());
    draw(cx);
    assert_eq!(value(cx, "exclude"), "Green");
    let select_all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    cx.simulate_click(include, Default::default());
    cx.simulate_keystrokes(select_all);
    cx.simulate_input("Test");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(value(cx, "include"), "Blueberry");
    cx.simulate_click(include, Default::default());
    cx.simulate_keystrokes(select_all);
    cx.simulate_input(" Other,Id ");
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(value(cx, "include"), "OtherId");

    // A long menu can scroll all the way to either end without painting a
    // highlighted row over the rounded edge of the floating panel.
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.snap.views.vrchat.zones =
                (0..30).map(|i| (PLUG.into(), format!("Zone{i}"))).collect();
            cx.notify();
        });
    });
    cx.simulate_click(include, Default::default());
    cx.simulate_keystrokes(select_all);
    cx.simulate_input("Zone");
    draw(cx);
    cx.simulate_keystrokes("up");
    draw(cx);
    draw(cx);
    let popup = cx.debug_bounds("suggestion-list").unwrap();
    let last = cx.debug_bounds("suggestion-29").unwrap();
    assert!(last.bottom() <= popup.bottom() - px(4.));
    assert!(last.top() >= popup.top() + px(4.));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.snap.views.vrchat.zones.reverse();
            cx.notify();
        });
    });
    draw(cx);
    draw(cx);
    let first = cx.debug_bounds("suggestion-0").unwrap();
    assert!(first.top() >= popup.top() + px(4.));
    assert!(first.bottom() <= popup.bottom() - px(4.));
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(value(cx, "include"), "Zone29");

    // A few wrapped rows can exceed the viewport even when the same
    // number of single-line rows would fit without scrolling.
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.snap.views.vrchat.zones = vec![
                (PLUG.into(), "Zone name ".repeat(75)),
                (PLUG.into(), "Zone detail ".repeat(65)),
                (PLUG.into(), "ZoneLast".into()),
            ];
            cx.notify();
        });
    });
    cx.simulate_click(include, Default::default());
    cx.simulate_keystrokes(select_all);
    cx.simulate_input("Zone");
    draw(cx);
    let popup = cx.debug_bounds("suggestion-list").unwrap();
    let first = cx.debug_bounds("suggestion-0").unwrap();
    let last = cx.debug_bounds("suggestion-2").unwrap();
    assert!(first.size.height > last.size.height);
    assert!(last.bottom() > popup.bottom());
    cx.simulate_keystrokes("up");
    draw(cx);
    draw(cx);
    let last = cx.debug_bounds("suggestion-2").unwrap();
    assert!(last.bottom() <= popup.bottom() - px(4.));
    assert!(last.top() >= popup.top() + px(4.));
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(value(cx, "include"), "ZoneLast");
}
