use super::*;
use gpui::{TestAppContext, size};

use crate::plugins::intiface::config::new_output;
use crate::plugins::{links::new_link, vrchat::config::PARAM};

#[test]
fn reload_distinguishes_an_unrelated_link_edit_from_ambiguous_reordering() {
    let path = "/outputs/0/links/0/parameter";
    let mut original = crate::tests::configured(new_link(PARAM));
    let mut edited = original.clone();
    edited["outputs"][0]["links"][0]["enabled"] = json!(false);
    assert!(fields::same_field(&original, &edited, path));
    let other = edited["outputs"][0]["links"][0].clone();
    original["outputs"][0]["links"]
        .as_array_mut()
        .unwrap()
        .push(other);
    let mut reordered = original.clone();
    reordered["outputs"][0]["links"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    assert!(!fields::same_field(&original, &reordered, path));
    let mut removed = original.clone();
    removed["outputs"][0]["links"] = json!([]);
    assert!(!fields::same_field(&original, &removed, path));
}

#[gpui::test]
fn unchanged_edits_keep_the_published_routes(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.change(|c| c["outputs"] = json!([new_output("intiface.0.0")]), cx);
            let before = app.state.lock().unwrap().config.clone();
            assert!(!app.change(|c| c["outputs"][0]["linear"] = json!({}), cx));
            assert!(!app.change(|_| {}, cx));
            assert!(Arc::ptr_eq(&before, &app.state.lock().unwrap().config));
            assert!(app.change(|c| c["plugins"]["vrchat"]["useOscQuery"] = json!(false), cx));
            let after = app.state.lock().unwrap().config.clone();
            assert!(!after.plugins.vrchat.use_osc_query);
            assert!(Arc::ptr_eq(&before.outputs, &after.outputs));
            assert!(app.change(|c| c["outputs"][0]["enabled"] = json!(false), cx));
            assert!(!Arc::ptr_eq(
                &before.outputs,
                &app.state.lock().unwrap().config.outputs
            ));
        });
    });
}

#[gpui::test]
fn device_confirmation_survives_refresh_and_rejects_stale_edits(cx: &mut TestAppContext) {
    use std::sync::Mutex;
    let dir = tempfile::tempdir().unwrap();
    let mut config = Document::open(dir.path(), DocumentKind::Config);
    let history = Document::open(dir.path(), DocumentKind::History);
    let mut data = defaults();
    data["outputs"] = json!([new_output("intiface.0.0")]);
    config.edit(data).unwrap();
    assert!(config.flush());
    let state = Arc::new(Mutex::new(crate::runtime::Runtime::default()));
    cx.update(gpui_kit::init);
    cx.update(install_prompts);
    let (app, cx) =
        cx.add_window_view(move |window, cx| Desktop::new(config, history, state, window, cx));
    cx.simulate_resize(size(px(1024.), px(768.)));

    for (answer, reload, remaining) in [
        ("escape", false, 1),
        ("dialog-1", false, 1),
        ("dialog-0", true, 1),
        ("dialog-0", false, 0),
    ] {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let trash = cx.debug_bounds("remove/outputs/0").unwrap().center();
        cx.simulate_click(trash, Default::default());
        cx.update(|window, _| assert!(window.has_active_prompt()));
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                assert!(app.confirming);
                assert_eq!(list(&app.config.data["outputs"]).len(), 1);
                if reload {
                    app.config.reload();
                }
                app.poll(cx);
            });
            window.draw(cx).clear(cx);
        });
        if answer == "escape" {
            cx.simulate_keystrokes("escape");
        } else {
            let button = cx.debug_bounds(answer).unwrap().center();
            cx.simulate_click(button, Default::default());
        }
        cx.run_until_parked();
        cx.update(|_, cx| assert!(app.read(cx).confirming));
        cx.executor().advance_clock(Duration::from_millis(220));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(!app.read(cx).confirming);
            assert_eq!(list(&app.read(cx).config.data["outputs"]).len(), remaining);
        });
    }
    assert!(crate::ui::tests::save(&app, cx));
    let saved = Document::open(dir.path(), DocumentKind::Config);
    assert_eq!(saved.data["outputs"], json!([]));
}

#[gpui::test]
fn deletion_preserves_other_panels_and_editors(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            let mut data = defaults();
            data["outputs"] = json!([
                new_output("intiface.0.0"),
                new_output("intiface.1.0"),
                new_output("intiface.2.0")
            ]);
            app.config.edit(data).unwrap();
            app.open.extend([
                "intiface".into(),
                "/outputs/0".into(),
                "/outputs/1/linear".into(),
                "/outputs/2".into(),
                "/outputs/2/links/0".into(),
            ]);
            let path = "/plugins/vrchat/maxLevelParam";
            let (_, field) = app.bound_input(
                &V::Null,
                (FieldRole::Optional, path),
                ("Field", ""),
                window,
                cx,
            );
            app.remove_item("/outputs", 1, cx);
            assert_eq!(app.config.data["outputs"][1]["id"], "intiface.2.0");
            assert!(app.fields.is_current(path, &field));
            assert_eq!(
                app.open,
                HashSet::from([
                    "intiface".into(),
                    "/outputs/0".into(),
                    "/outputs/1".into(),
                    "/outputs/1/links/0".into(),
                ])
            );
        });
    });
}

#[gpui::test]
fn edit_and_close_device(cx: &mut TestAppContext) {
    use std::sync::Mutex;
    let dir = tempfile::tempdir().unwrap();
    let mut config = Document::open(dir.path(), DocumentKind::Config);
    let history = Document::open(dir.path(), DocumentKind::History);
    let mut data = defaults();
    data["outputs"] = json!([new_output("intiface.0.0")]);
    config.edit(data).unwrap();
    let state = Arc::new(Mutex::new(crate::runtime::Runtime::default()));
    cx.update(gpui_kit::init);
    let (app, cx) =
        cx.add_window_view(move |window, cx| Desktop::new(config, history, state, window, cx));
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let thumb = "thumb-/outputs/0/enabled";
    let start = cx.debug_bounds(thumb).unwrap();
    let header = cx.debug_bounds("accordion-/outputs/0").unwrap();
    cx.simulate_click(header.center(), Default::default());
    cx.update(|window, cx| {
        assert!(app.read(cx).open.contains("/outputs/0"));
        window.draw(cx).clear(cx);
    });
    let frame = |cx: &mut gpui::VisualTestContext, ms| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds(thumb).unwrap()
    };
    let opening = frame(cx, 60);
    let expanded = frame(cx, 350);
    assert!(start.top() < opening.top() && opening.top() < expanded.top());
    cx.simulate_click(expanded.center(), Default::default());
    frame(cx, 0);
    let switching = frame(cx, 60);
    let disabled = frame(cx, 150);
    assert!(expanded.left() > switching.left() && switching.left() > disabled.left());
    cx.update(|_, cx| {
        assert_eq!(app.read(cx).config.data["outputs"][0]["enabled"], false);
    });
    assert!(crate::ui::tests::save(&app, cx));
    let saved = Document::open(dir.path(), DocumentKind::Config);
    assert_eq!(saved.data["outputs"][0]["enabled"], false);
}

#[gpui::test]
fn edit_in_both_locales(cx: &mut TestAppContext) {
    use std::sync::Mutex;
    let dir = tempfile::tempdir().unwrap();
    let mut config = Document::open(dir.path(), DocumentKind::Config);
    let history = Document::open(dir.path(), DocumentKind::History);
    let mut c = defaults();
    let mut out = new_output("intiface.0.0");
    out["linear"] = json!({"maxv":2});
    for kind in ["constant", PARAM, "systemAudio"] {
        out["links"].as_array_mut().unwrap().push(new_link(kind))
    }
    c["outputs"] = json!([out]);
    config.edit(c).unwrap();
    let state = Arc::new(Mutex::new(crate::runtime::Runtime::default()));
    cx.update(gpui_kit::init);
    let (app, cx) =
        cx.add_window_view(move |window, cx| Desktop::new(config, history, state, window, cx));
    cx.simulate_resize(size(px(750.), px(600.)));
    for language in ["en", "ja"] {
        for page in [Page::Home, Page::Logs, Page::AvatarDebugger] {
            cx.update(|window, cx| {
                app.update(cx, |app, cx| {
                    app.language = language.to_string();
                    app.translate(cx);
                    app.page = page;
                    app.open.extend(
                        ["vrchat", "advanced", "intiface", "diagnostics"].map(String::from),
                    );
                    app.open.insert("/outputs/0".into());
                    app.open.insert("/outputs/0/linear".into());
                    for n in 0..6 {
                        app.open.insert(format!("/outputs/0/links/{n}"));
                    }
                    cx.notify();
                });
                window.draw(cx).clear(cx);
            });
        }
    }
    cx.update(|_, cx| {
        app.update(cx, |app, cx| {
            app.commit(
                FieldRole::RequiredText,
                "/outputs/0/links/4/parameter",
                "  Test  ".into(),
                cx,
            );
            app.commit(
                FieldRole::OptionalNumber,
                "/outputs/0/linear/maxv",
                "4".into(),
                cx,
            );
            assert!(app.config.flush());
            app.config.reload();
            assert_eq!(
                app.config.data["outputs"][0]["links"][4]["parameter"],
                "Test"
            );
            assert_eq!(app.config.data["outputs"][0]["linear"]["maxv"], 4.);
        })
    });
}
