use super::*;
use gpui::{TestAppContext, size};

use crate::plugins::{
    intiface::{OutputSnapshot, config::new_output},
    links::new_link,
};

pub(crate) fn test_desktop(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Desktop>,
    &mut gpui::VisualTestContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let config = Document::open(dir.path(), DocumentKind::Config);
    let history = Document::open(dir.path(), DocumentKind::History);
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(move |window, cx| {
        Desktop::new(config, history, Default::default(), window, cx)
    });
    (dir, view, cx)
}

impl Desktop {
    pub(crate) fn show_debugger(&mut self) {
        self.page = Page::AvatarDebugger;
    }

    pub(crate) fn expand_panels(&mut self, keys: &[&str]) {
        self.open.extend(keys.iter().map(|key| key.to_string()));
    }

    pub(crate) fn test_config(&self) -> &V {
        &self.config.data
    }
}

#[gpui::test]
fn device_and_link_levels_follow_ticks_before_the_next_poll(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let id = "intiface.0.0";
    let shared = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let mut output = new_output(id);
            output["links"] = json!([new_link("systemAudio")]);
            app.change(|c| c["outputs"] = json!([output]), cx);
            let raw = json!({"0":{
                "DeviceIndex":0,
                "DeviceName":"Mock",
                "DeviceFeatures":{"0":{
                    "FeatureIndex":0,
                    "FeatureDescription":"Mock",
                    "Output":{"Vibrate":{"Value":[0,100]}}
                }}
            }});
            {
                let mut state = app.state.lock().unwrap();
                state.outputs.intiface.devices =
                    crate::plugins::intiface::devices::devices(&raw, &state.config).unwrap();
            }
            app.refresh_snapshot();
            app.start_polling(cx);
            app.state.clone()
        })
    });
    cx.run_until_parked();
    // No clock advance. Several ticks before GPUI runs must not queue stale readings.
    let send = |value| {
        let mut state = shared.lock().unwrap();
        state.inputs.audio = Some(crate::plugins::audio::Level {
            measured: Instant::now(),
            value,
        });
        crate::plugins::intiface::Intiface::tick(&mut state);
    };
    send(0.25);
    send(0.75);
    assert_eq!(
        shared.lock().unwrap().level_updates.as_ref().unwrap().len(),
        1
    );
    cx.run_until_parked();
    cx.update(|_, cx| {
        let snap = &view.read(cx).snap;
        let output = &snap.views.intiface.outputs[id];
        assert_eq!(output.level, 0.75);
        assert_eq!(output.link_levels, [0.75]);
        assert!(!shared.lock().unwrap().changed(SnapshotRequest::Home, snap));
    });
    send(0.);
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(view.read(cx).snap.views.intiface.outputs[id].level, 0.);
        view.update(cx, |app, _| {
            app.page = Page::Logs;
            app.refresh_snapshot();
        });
    });
    send(1.);
    cx.run_until_parked();
    cx.update(|_, cx| assert!(view.read(cx).snap.views.intiface.outputs.is_empty()));
}

#[gpui::test]
fn middle_scroll_on_all_pages(cx: &mut TestAppContext) {
    use gpui::point;
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(600.)));
    let start = point(px(400.), px(300.));
    for page in [Page::Home, Page::AvatarDebugger, Page::Logs] {
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.page = page;
                app.snap.views.debugger.params =
                    (0..200).map(|i| (format!("Test{i}"), json!(i))).collect();
                app.snap.logs = "One log line\n".repeat(300);
                for i in 0..20 {
                    app.snap.views.intiface.outputs.insert(
                        format!("intiface.{i}.0"),
                        OutputSnapshot {
                            selection: json!({"device":{"DeviceName":"Mock Device"}}).into(),
                            level: 0.,
                            link_levels: vec![],
                        },
                    );
                }
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        let frame = |cx: &mut gpui::VisualTestContext| {
            cx.executor().advance_clock(Duration::from_millis(35));
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.draw(cx).clear(cx);
                let app = view.read(cx);
                match page {
                    Page::Home => app.home.scroll.offset().y,
                    Page::Logs => app.logs.text.as_ref().unwrap().read(cx).scroll_offset().y,
                    Page::AvatarDebugger => app.debugger.scroll.offset().y,
                }
            })
        };
        frame(cx);
        let before = frame(cx);
        let sign = if page == Page::Logs { -1. } else { 1. };
        let away = point(start.x, start.y + px(85. * sign));
        let back = point(start.x, start.y - px(85. * sign));
        cx.simulate_mouse_move(start, None, Default::default());
        cx.simulate_mouse_down(start, MouseButton::Middle, Default::default());
        cx.simulate_mouse_up(start, MouseButton::Middle, Default::default());
        assert_eq!(before, frame(cx));
        cx.simulate_mouse_move(away, None, Default::default());
        let first = frame(cx);
        let second = frame(cx);
        assert!(
            (first - second) * sign > px(0.),
            "{page:?}: {before} {first} {second}"
        );
        cx.simulate_mouse_move(back, None, Default::default());
        let reversed = frame(cx);
        assert!((reversed - second) * sign > px(0.), "{page:?}");
        cx.simulate_keystrokes("escape");
        assert_eq!(reversed, frame(cx), "{page:?}");
        cx.simulate_mouse_move(start, None, Default::default());
        cx.simulate_mouse_down(start, MouseButton::Middle, Default::default());
        cx.simulate_mouse_move(away, MouseButton::Middle, Default::default());
        let held = frame(cx);
        assert!((reversed - held) * sign > px(0.), "{page:?}");
        cx.simulate_mouse_up(away, MouseButton::Middle, Default::default());
        assert_eq!(held, frame(cx), "{page:?}");
        if page == Page::Logs {
            cx.update(|_, cx| assert!(view.read(cx).logs.paused));
        }
    }
}

#[gpui::test]
fn history_updates_while_logs_are_paused_and_invalid_files_stay_blocked(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.page = Page::Logs;
            app.state.lock().unwrap().log("First");
            app.refresh_snapshot();
            let frozen = app.snap.logs.clone();
            app.logs.paused = true;
            let mut runtime = app.state.lock().unwrap();
            for time in [42, 57] {
                for index in 0..32 {
                    let selection = json!({
                        "device":{"DeviceIndex": index, "DeviceName":"Mock","DeviceFeatures":{}},
                        "feature":{"FeatureIndex":0, "FeatureDescription":"Mock"},
                        "selectedOutput":"Vibrate"
                    });
                    runtime.seen.push(crate::runtime::Seen {
                        plugin: "intiface",
                        id: format!("intiface.{index}.0"),
                        selection: selection.into(),
                        time,
                    });
                }
            }
            runtime.log("Next");
            drop(runtime);
            app.poll(cx);
            assert_eq!(app.snap.logs, frozen);
            let history = &app.history.data["deviceHistory"];
            assert_eq!(history.as_object().unwrap().len(), 32);
            assert_eq!(history["intiface.0.0"]["firstSeen"], 42);
            assert_eq!(history["intiface.0.0"]["lastSeen"], 57);
            app.logs.paused = false;
            app.refresh_snapshot();
            assert!(app.snap.logs.ends_with("Next"));
            let path = dir.path().join(DocumentKind::History.filename());
            std::fs::write(&path, "bad history").unwrap();
            app.history.reload();
            app.state.lock().unwrap().seen.push(crate::runtime::Seen {
                plugin: "intiface",
                id: "ignored".into(),
                selection: V::Null.into(),
                time: 100,
            });
            app.poll(cx);
            assert!(app.history.invalid);
            assert!(app.state.lock().unwrap().seen.is_empty());
            assert_eq!(std::fs::read_to_string(path).unwrap(), "bad history");
        });
    });
}
