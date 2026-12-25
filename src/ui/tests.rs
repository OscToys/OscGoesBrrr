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

pub(super) fn save(view: &Entity<Desktop>, cx: &mut gpui::VisualTestContext) -> bool {
    let task = cx.update(|_, cx| view.update(cx, |app, cx| app.save_before_close(cx)));
    cx.run_until_parked();
    assert!(task.is_ready());
    gpui::block_on(task)
}

#[gpui::test]
fn reset_requires_the_revision_shown_before_confirmation(cx: &mut TestAppContext) {
    cx.update(install_prompts);
    let (dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(900.)));
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            app.set_language("en", cx);
            app.expand_panels(&["dev"]);
            assert!(app.config.flush());
            cx.notify();
        });
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    let button = cx.debug_bounds("reset-config.json").unwrap().center();
    cx.simulate_click(button, Default::default());
    cx.run_until_parked();
    let mut newer = defaults();
    newer["outputs"] = json!([new_output("intiface.123.0")]);
    let path = dir.path().join("config.json");
    fs::write(&path, newer.to_string()).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.poll_storage(true, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(window.has_active_prompt());
        assert_eq!(view.read(cx).config.data["outputs"], newer["outputs"]);
        window.draw(cx).clear(cx);
    });
    let accept = cx.debug_bounds("dialog-0").unwrap().center();
    cx.simulate_click(accept, Default::default());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.confirming);
        assert_eq!(app.error, app.t("settingsChanged"));
        assert_eq!(app.config.data["outputs"], newer["outputs"]);
    });
    assert_eq!(fs::read_to_string(path).unwrap(), newer.to_string());
}

fn accessibility_tree(cx: &mut gpui::VisualTestContext) -> V {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
    })
}

#[gpui::test]
fn open_menus_are_invalidated_by_replacing_their_rows(cx: &mut TestAppContext) {
    use crate::plugins::vrchat::config::TOUCH;

    let (dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1200.), px(1800.)));
    cx.simulate_accessibility_activation();
    let mut original = defaults();
    let mut first = new_output("intiface.0.0");
    first["links"] = json!([new_link(TOUCH)]);
    let second = new_output("intiface.1.0");
    original["outputs"] = json!([first, second]);
    let mut replacement = first.clone();
    replacement["id"] = json!("intiface.2.0");
    for (selector, outputs) in [
        ("menu-/outputs/0/links", json!([second, first])),
        ("menu-/outputs/0/links", json!([second])),
        (
            "menu-/outputs/0/links/0/mutators",
            json!([replacement, second]),
        ),
    ] {
        cx.update(|window, cx| {
            cx.set_reduce_motion(true);
            view.update(cx, |app, cx| {
                app.set_language("en", cx);
                app.config.edit(original.clone()).unwrap();
                assert!(app.config.flush());
                app.expand_panels(&["/outputs/0", "/outputs/0/links/0"]);
                cx.notify();
            });
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        let anchor = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(anchor.center(), Default::default());
        cx.run_until_parked();
        let popup = |cx: &mut gpui::VisualTestContext| {
            accessibility_tree(cx)["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["role"] == "MenuItem")
        };
        assert!(popup(cx), "{selector}");
        let mut data = defaults();
        data["outputs"] = outputs.clone();
        fs::write(dir.path().join("config.json"), data.to_string()).unwrap();
        cx.update(|_, cx| view.update(cx, |app, cx| app.poll_storage(true, cx)));
        cx.run_until_parked();
        assert!(!popup(cx));
        cx.simulate_keystrokes("down down down down down down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).config.data["outputs"], outputs));
    }
    let anchor = cx.debug_bounds("menu-/outputs/0/links").unwrap();
    cx.simulate_click(anchor.center(), Default::default());
    cx.run_until_parked();
    cx.simulate_keystrokes("down down down down down down enter");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let outputs = &view.read(cx).config.data["outputs"];
        assert_eq!(outputs[0]["id"], "intiface.2.0");
        assert_eq!(outputs[0]["links"][1]["kind"], "constant");
        assert_eq!(outputs[1], second);
    });
}

#[gpui::test]
fn home_controls_expose_localized_names_and_state(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1200.), px(1800.)));
    cx.simulate_accessibility_activation();
    for language in ["en", "ja"] {
        cx.update(|window, cx| {
            cx.set_reduce_motion(true);
            view.update(cx, |app, cx| {
                app.set_language(language, cx);
                let mut data = defaults();
                data["plugins"]["intiface"]["useIntifaceMdns"] = json!(false);
                data["plugins"]["intiface"]["intifaceAddress"] = json!("ws://localhost:3421");
                app.config.edit(data).unwrap();
                app.expand_panels(&["system", "intiface", "vrchat", "advanced"]);
                cx.notify();
            });
            window.activate_window();
        });
        let tree = accessibility_tree(cx);
        let nodes = tree["nodes"].as_object().unwrap();
        for node in nodes.values() {
            let aria = &node["aria"];
            if list(&aria["on_action"])
                .iter()
                .any(|action| action == "Focus")
            {
                assert!(!text(&aria["label"]).is_empty(), "{aria}");
            }
        }
        cx.update(|_, cx| {
            let app = view.read(cx);
            let control = |role: &str, key: &str| {
                let label = app.t(key);
                nodes
                    .values()
                    .map(|node| &node["aria"])
                    .find(|aria| aria["role"] == role && aria["label"] == label)
                    .unwrap_or_else(|| panic!("missing {role} {label}"))
            };
            for key in ["home", "logs", "avatarDebugger", "discord", "group"] {
                assert_eq!(control("Button", key)["selected"], key == "home");
            }
            control("Button", "addTarget");
            assert_eq!(control("CheckBox", "betaUpdates")["toggled"], "False");
            assert_eq!(control("Button", "language")["expanded"], false);
            assert_eq!(control("Button", "advanced")["expanded"], true);
            assert_eq!(
                control("TextInput", "server")["placeholder"],
                "ws://localhost:12345"
            );
            for key in ["server", "maxLevel", "directory"] {
                control("TextInput", key);
            }
            for (key, help, toggled) in [
                ("mdns", "mdnsHelp", "False"),
                ("useQuery", "useQueryHelp", "True"),
            ] {
                let switch = control("Switch", key);
                assert_eq!(switch["toggled"], toggled);
                assert_eq!(switch["description"], app.t(help));
            }
            control("Alert", "noIntiface");
            control("Alert", "searchingForVrchat");
        });
    }
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            fs::write(&app.config.path, "{").unwrap();
            app.config.reload();
            cx.notify();
        })
    });
    let tree = accessibility_tree(cx);
    let paused = cx.update(|_, cx| view.read(cx).t("outputsPaused"));
    assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
        node["aria"]["role"] == "Alert" && text(&node["aria"]["label"]).contains(&paused)
    }));
}

#[gpui::test]
fn localized_prompts_keep_keyboard_focus_on_their_actions(cx: &mut TestAppContext) {
    cx.update(install_prompts);
    let (dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(1200.)));
    cx.simulate_accessibility_activation();
    let path = dir.path().join("config.json");
    for language in ["en", "ja"] {
        let t =
            |cx: &mut gpui::VisualTestContext, key: &str| cx.update(|_, cx| view.read(cx).t(key));
        cx.update(|window, cx| {
            cx.set_reduce_motion(true);
            view.update(cx, |app, cx| {
                app.set_language(language, cx);
                app.expand_panels(&["dev"]);
                let mut data = defaults();
                data["outputs"] = json!([new_output("intiface.0.0")]);
                fs::write(&path, data.to_string()).unwrap();
                app.config.reload();
                assert!(app.history.flush());
                cx.notify();
            });
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        let cancel = t(cx, "cancel");
        let reset = t(cx, "resetFile").replace("{{file}}", "config.json");
        for (selector, title, detail, choices) in [
            (
                "reset-config.json",
                reset.clone(),
                t(cx, "overwrite")
                    .replace("{{file}}", "config.json")
                    .replace("{{label}}", &t(cx, "settings")),
                vec![cancel.clone(), reset],
            ),
            (
                "remove/outputs/0",
                t(cx, "removeDevice"),
                t(cx, "removeWarning"),
                vec![cancel.clone(), t(cx, "remove")],
            ),
            (
                "close",
                t(cx, "unsavedChanges"),
                t(cx, "fileChanged").replace("{{file}}", "config.json"),
                vec![cancel.clone(), t(cx, "quitWithoutSaving"), t(cx, "retry")],
            ),
        ] {
            let previous = if selector == "close" {
                Some(cx.update(|window, cx| {
                    window.focus_next(cx);
                    let prior = window.focused(cx).unwrap();
                    view.update(cx, |app, cx| {
                        app.change(|c| c["releaseChannel"] = json!("beta"), cx);
                        fs::write(&path, defaults().to_string()).unwrap();
                        app.request_close(window, cx);
                    });
                    prior
                }))
            } else {
                let button = cx.debug_bounds(selector).unwrap().center();
                cx.simulate_click(button, Default::default());
                None
            };
            cx.run_until_parked();
            let tree = accessibility_tree(cx);
            let nodes = tree["nodes"].as_object().unwrap();
            let dialog = nodes
                .values()
                .find(|n| n["aria"]["role"] == "AlertDialog")
                .unwrap();
            assert_eq!(dialog["aria"]["label"], title);
            assert_eq!(dialog["aria"]["description"], detail);
            let actions = list(&dialog["children"]);
            assert_eq!(actions.len(), choices.len());
            for (id, label) in actions.iter().zip(&choices) {
                let aria = &nodes[text(id)]["aria"];
                assert_eq!(aria["role"], "Button");
                assert_eq!(&aria["label"], label);
                assert!(list(&aria["on_action"]).iter().any(|a| a == "Click"));
            }
            let focused = |cx: &mut gpui::VisualTestContext| {
                let tree = accessibility_tree(cx);
                tree["nodes"][text(&tree["gpui_focus"])]["aria"]["label"].clone()
            };
            assert_eq!(focused(cx), cancel);
            for label in choices.iter().skip(1).chain(choices.first()) {
                cx.simulate_keystrokes("tab");
                assert_eq!(&focused(cx), label);
            }
            cx.simulate_keystrokes("shift-tab");
            assert_eq!(&focused(cx), choices.last().unwrap());
            cx.simulate_keystrokes("tab enter");
            cx.run_until_parked();
            cx.update(|window, cx| {
                assert!(!window.has_active_prompt());
                assert!(!view.read(cx).confirming);
                if let Some(prior) = previous {
                    assert!(prior.is_focused(window));
                }
            });
        }
    }
}

#[gpui::test]
fn config_errors_pause_outputs_until_repair_or_successful_retry(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    let path = dir.path().join("config.json");
    let mut drive = |action: fn(&mut Desktop, &mut Context<Desktop>)| {
        cx.update(|_, cx| view.update(cx, action));
        cx.run_until_parked();
    };
    drive(|app, cx| {
        app.change(
            |c| {
                let mut output = new_output("intiface.0.0");
                output["links"] = json!([
                    new_link("constant"),
                    new_link("systemAudio"),
                    new_link(crate::plugins::vrchat::config::TOUCH),
                ]);
                c["outputs"] = json!([output]);
                c["plugins"]["intiface"]["useIntifaceMdns"] = json!(false);
            },
            cx,
        );
        app.queue_file(DocumentKind::Config, Operation::Save, cx);
    });
    let original = fs::read(&path).unwrap();
    let incomplete = ["intiface", "constant", "audio", "vrchat"].map(|plugin| {
        let mut config: V = serde_json::from_slice(&original).unwrap();
        config["plugins"].as_object_mut().unwrap().remove(plugin);
        config.to_string()
    });
    for damaged in std::iter::once("{".to_owned()).chain(incomplete) {
        fs::write(&path, &damaged).unwrap();
        drive(|app, cx| app.poll_storage(true, cx));
        drive(|app, _| {
            let state = app.state.lock().unwrap();
            assert!(!state.outputs_enabled());
            assert!(!state.config.plugins.intiface.use_intiface_mdns);
        });
        assert_eq!(fs::read_to_string(&path).unwrap(), damaged);
        fs::write(&path, &original).unwrap();
        drive(|app, cx| app.poll_storage(true, cx));
        drive(|app, _| assert!(app.state.lock().unwrap().outputs_enabled()));
    }
    drive(|app, cx| {
        app.change(|c| c["releaseChannel"] = json!("beta"), cx);
    });
    fs::write(&path, "{").unwrap();
    drive(|app, cx| app.queue_file(DocumentKind::Config, Operation::Reload, cx));
    assert!(!save(&view, cx));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.config.has_pending_changes());
        assert!(!app.state.lock().unwrap().outputs_enabled());
    });
    fs::write(&path, original).unwrap();
    assert!(save(&view, cx));
    cx.update(|_, cx| {
        let state = view.read(cx).state.lock().unwrap();
        assert!(state.outputs_enabled());
        assert_eq!(state.config.release_channel, ReleaseChannel::Beta);
    });
}

#[gpui::test]
fn discoveries_during_a_reset_are_recorded_only_in_the_new_history(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let seen = |id: &str| crate::runtime::Seen {
                plugin: "external",
                id: id.into(),
                selection: Arc::new(json!({})),
                time: 1,
            };
            app.state.lock().unwrap().seen.push(seen("old"));
            app.sync_runtime(cx);
            let mut job = app.history.begin(Operation::Reset);
            app.state.lock().unwrap().seen.push(seen("new"));
            app.sync_runtime(cx);
            assert_eq!(app.state.lock().unwrap().seen.len(), 1);
            job.perform();
            app.history.complete(job);
            app.sync_runtime(cx);
            let devices = &app.history.data["deviceHistory"];
            assert!(devices.get("old").is_none());
            assert_eq!(devices["new"]["firstSeen"], 1);
        });
    });
}

#[gpui::test]
fn live_migration_stops_devices_until_the_upgrade_is_saved(cx: &mut TestAppContext) {
    use crate::{
        plugins::{OutputPlugin, intiface::Intiface},
        tests::{
            configured,
            intiface::{read, vibration_session},
        },
    };
    let (dir, view, cx) = test_desktop(cx);
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("ws://{}", server.local_addr().unwrap());
    let mut config = configured(new_link("constant"));
    config["plugins"]["intiface"]["intifaceAddress"] = json!(address);
    config["plugins"]["intiface"]["useIntifaceMdns"] = json!(false);
    let shared = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.change(|c| *c = config, cx));
            app.state.clone()
        })
    });
    assert!(save(&view, cx));
    let worker = shared.clone();
    let handle = std::thread::spawn(move || Intiface.run(worker));
    let mut ws = vibration_session(&server, 10);
    let legacy = json!({
        "version": 4,
        "intifaceAddress": address,
        "useIntifaceMdns": false,
        "useOscQuery": true,
        "oscProxy": [],
        "outputs": [{
            "id": "intiface.0.0",
            "links": [{"kind":"constant","level":0.9}]
        }]
    });
    let first = dir.path().join("config.bak.1.json");
    let second = dir.path().join("config.bak.2.json");
    fs::write(&first, "previous").unwrap();
    fs::create_dir(&second).unwrap();
    fs::write(dir.path().join("config.json"), legacy.to_string()).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.poll_storage(true, cx)));
    cx.run_until_parked();
    assert!(!shared.lock().unwrap().outputs_enabled());
    assert!(!save(&view, cx));
    assert!(!shared.lock().unwrap().outputs_enabled());
    assert!((0..8).any(|_| read(&mut ws)[0]["OutputCmd"]["Command"]["Vibrate"]["Value"] == 0));
    assert!(ws.read().unwrap().is_close());
    assert_eq!(
        server.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    fs::remove_dir(&second).unwrap();
    assert!(save(&view, cx));
    let _resumed = vibration_session(&server, 90);
    shared.lock().unwrap().quit = true;
    handle.join().unwrap();
    assert_eq!(fs::read_to_string(&first).unwrap(), legacy.to_string());
    assert_eq!(fs::read_to_string(&second).unwrap(), "previous");
}

#[gpui::test]
fn close_conflict_stops_devices_until_cancelled(cx: &mut TestAppContext) {
    use crate::{
        plugins::{OutputPlugin, intiface::Intiface},
        tests::{
            configured,
            intiface::{read, vibration_session},
        },
    };
    let (dir, view, cx) = test_desktop(cx);
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = configured(new_link("constant"));
    config["plugins"]["intiface"] = json!({
        "version": 1,
        "intifaceAddress": format!("ws://{}", server.local_addr().unwrap()),
        "useIntifaceMdns": false
    });
    let shared = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_language("en", cx);
            assert!(app.change(|c| *c = config, cx));
            app.state.clone()
        })
    });
    let worker = shared.clone();
    let handle = std::thread::spawn(move || Intiface.run(worker));
    let mut ws = vibration_session(&server, 10);
    fs::write(dir.path().join("config.json"), "conflict").unwrap();
    cx.update(|window, cx| view.update(cx, |app, cx| app.request_close(window, cx)));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    assert!(!shared.lock().unwrap().outputs_enabled());
    let stopped = (0..8).any(|_| read(&mut ws)[0]["OutputCmd"]["Command"]["Vibrate"]["Value"] == 0);
    assert!(stopped);
    assert!(ws.read().unwrap().is_close());
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(shared.lock().unwrap().outputs_enabled());
    let _resumed = vibration_session(&server, 10);
    shared.lock().unwrap().quit = true;
    handle.join().unwrap();
}

#[gpui::test]
fn application_quit_flushes_immediate_edits_and_retries_both_documents(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    let config = dir.path().join("config.json");
    let history = dir.path().join("backendData.json");
    let (quit, requests) = async_channel::bounded(1);
    fs::write(&config, "external").unwrap();
    fs::write(&history, "external").unwrap();
    let state = cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            Desktop::listen_for_quit(requests, window, cx);
            app.set_language("en", cx);
            app.change(|config| config["releaseChannel"] = json!("beta"), cx);
            app.state.lock().unwrap().seen.push(crate::runtime::Seen {
                plugin: "external",
                id: "latest".into(),
                selection: Arc::new(json!({})),
                time: 123,
            });
            app.state.clone()
        })
    });
    quit.try_send(()).unwrap();
    cx.run_until_parked();
    let detail = cx.pending_prompt().unwrap().1;
    assert!(detail.contains("config.json") && detail.contains("backendData.json"));
    assert!(state.lock().unwrap().close_requested);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(!state.lock().unwrap().close_requested);
    assert_eq!(fs::read_to_string(&config).unwrap(), "external");
    assert_eq!(fs::read_to_string(&history).unwrap(), "external");
    quit.try_send(()).unwrap();
    cx.run_until_parked();
    fs::remove_file(&config).unwrap();
    fs::remove_file(&history).unwrap();
    cx.simulate_prompt_answer("Try Again");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    let saved: V = serde_json::from_slice(&fs::read(config).unwrap()).unwrap();
    assert_eq!(saved["releaseChannel"], "beta");
    let saved: V = serde_json::from_slice(&fs::read(history).unwrap()).unwrap();
    assert_eq!(saved["deviceHistory"]["latest"]["firstSeen"], 123);
}

#[gpui::test]
fn close_conflict_can_be_cancelled_and_retried(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    let path = dir.path().join("config.json");
    fs::write(&path, "external").unwrap();
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.set_language("en", cx);
            app.request_close(window, cx);
        });
    });
    cx.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("config.json"));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "external");
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            assert!(!app.confirming);
            assert!(app.config.has_pending_changes());
            app.request_close(window, cx);
        });
    });
    cx.run_until_parked();
    fs::remove_file(&path).unwrap();
    cx.simulate_prompt_answer("Try Again");
    cx.run_until_parked();
    assert!(path.exists());
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn quit_without_saving_preserves_the_external_file(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    let path = dir.path().join("backendData.json");
    fs::write(&path, "external history").unwrap();
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.set_language("en", cx);
            app.request_close(window, cx);
        });
    });
    cx.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("backendData.json"));
    cx.simulate_prompt_answer("Quit Without Saving");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(path).unwrap(), "external history");
    assert!(dir.path().join("config.json").exists());
}

#[gpui::test]
fn automatic_reload_retains_text_focus_and_commits_to_the_new_document(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    edit_filter_during_reload(&dir, &view, cx, |data| {
        data["releaseChannel"] = json!("beta")
    });
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.fields.is_focused(FILTER_PATH));
        assert_eq!(app.config.data["releaseChannel"], "beta");
        assert!(app.recovered_drafts.is_empty());
    });
    cx.simulate_keystrokes("enter");
    assert!(save(&view, cx));
    let doc = Document::open(dir.path(), DocumentKind::Config);
    assert_eq!(doc.data["releaseChannel"], "beta");
    assert_eq!(doc.data.pointer(FILTER_PATH).unwrap(), "blue");
}

const FILTER_PATH: &str = "/outputs/0/links/0/filter/include/0";

fn edit_filter_during_reload(
    dir: &tempfile::TempDir,
    view: &Entity<Desktop>,
    cx: &mut gpui::VisualTestContext,
    external: impl FnOnce(&mut V),
) {
    let mut output = new_output("intiface.0.0");
    output["links"][0]["filter"] = json!({"include":[""],"exclude":[]});
    let mut second = output.clone();
    second["id"] = json!("intiface.1.0");
    cx.simulate_resize(size(px(1024.), px(1080.)));
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        window.activate_window();
        view.update(cx, |app, cx| {
            app.set_language("en", cx);
            app.change(|data| data["outputs"] = json!([output, second]), cx);
            app.expand_panels(&["/outputs/0", "/outputs/0/links/0"]);
        });
    });
    assert!(save(view, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let field = cx
        .debug_bounds("filter-/outputs/0/links/0/filter/include/0")
        .unwrap();
    cx.simulate_click(field.center(), Default::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("b l u e");
    cx.update(|_, cx| assert!(view.read(cx).fields.is_focused(FILTER_PATH)));
    let path = dir.path().join("config.json");
    let mut data: V = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    external(&mut data);
    fs::write(&path, data.to_string()).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.poll_storage(true, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui::test]
fn conflicting_reload_keeps_a_copyable_draft_until_discarded(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    edit_filter_during_reload(&dir, &view, cx, |data| {
        *data.pointer_mut(FILTER_PATH).unwrap() = json!("red");
    });
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.config.data.pointer(FILTER_PATH).unwrap(), "red");
        assert!(!app.fields.has_focus());
        assert_eq!(app.recovered_drafts, ["blue"]);
    });
    cx.update(|window, cx| view.update(cx, |app, cx| app.request_close(window, cx)));
    cx.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("draft"));
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let copy = cx.debug_bounds("copy-draft").unwrap();
    cx.simulate_click(copy.center(), Default::default());
    cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "blue"));
    let discard = cx.debug_bounds("discard-draft").unwrap();
    cx.simulate_click(discard.center(), Default::default());
    assert!(save(&view, cx));
    let doc = Document::open(dir.path(), DocumentKind::Config);
    assert_eq!(doc.data.pointer(FILTER_PATH).unwrap(), "red");
}

#[gpui::test]
fn reordering_outputs_never_redirects_a_draft_to_the_new_row(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    edit_filter_during_reload(&dir, &view, cx, |data| {
        data["outputs"].as_array_mut().unwrap().swap(0, 1);
    });
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.recovered_drafts, ["blue"]);
        assert_eq!(app.config.data["outputs"][0]["id"], "intiface.1.0");
        for output in list(&app.config.data["outputs"]) {
            assert_eq!(output["links"][0]["filter"]["include"][0], "");
        }
        assert!(!app.config.has_pending_changes());
    });
}

#[gpui::test]
fn typing_dev_in_a_home_field_is_ordinary_input(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let mut output = new_output("intiface.0.0");
    output["links"][0]["filter"] = json!({"include":[""],"exclude":[]});
    cx.simulate_resize(size(px(1024.), px(1080.)));
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        window.activate_window();
        view.update(cx, |app, cx| {
            app.change(|data| data["outputs"] = json!([output]), cx);
            app.expand_panels(&["/outputs/0", "/outputs/0/links/0"]);
        });
        window.draw(cx).clear(cx);
    });
    let field = cx
        .debug_bounds("filter-/outputs/0/links/0/filter/include/0")
        .unwrap();
    cx.simulate_click(field.center(), Default::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("d e v");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.fields.has_focus());
        assert!(!app.developer_controls());
    });
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).config.data["outputs"][0]["links"][0]["filter"]["include"][0],
            "dev"
        );
    });
}

#[gpui::test]
fn developer_sequence_is_home_only_and_ignores_shortcuts(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("ctrl-d e v");
    cx.update(|_, cx| assert!(!view.read(cx).developer_controls()));
    cx.simulate_keystrokes("d e v");
    cx.update(|_, cx| {
        assert!(view.read(cx).developer_controls());
        view.update(cx, |app, _| {
            app.open.remove("dev");
            app.page = Page::Logs;
        });
    });
    cx.simulate_keystrokes("d e v");
    cx.update(|_, cx| assert!(!view.read(cx).open.contains("dev")));
}

#[gpui::test]
fn accessible_names_follow_the_visible_link_editor(cx: &mut TestAppContext) {
    use crate::plugins::vrchat::config::TOUCH;

    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1200.), px(1800.)));
    cx.simulate_accessibility_activation();
    for (language, count, count_label, unlink, feature, players) in [
        (
            "en",
            1,
            "1 link",
            "Unlink output",
            "Hands / Feet / Head / SPS Plugs",
            "players",
        ),
        (
            "en",
            2,
            "2 links",
            "Unlink output",
            "Hands / Feet / Head / SPS Plugs",
            "players",
        ),
        (
            "ja",
            1,
            "リンク1件",
            "デバイスのリンクを解除",
            "手・足・頭・SPSプラグ",
            "プレイヤー",
        ),
    ] {
        let tree: V = cx.update(|window, cx| {
            cx.set_reduce_motion(true);
            view.update(cx, |app, cx| {
                app.set_language(language, cx);
                let mut output = new_output("intiface.0.0");
                output["links"] = V::Array(vec![new_link(TOUCH); count]);
                app.change(|c| c["outputs"] = json!([output]), cx);
                app.expand_panels(&["/outputs/0", "/outputs/0/links/0"]);
                cx.notify();
            });
            window.draw(cx).clear(cx);
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
        });
        let nodes = tree["nodes"].as_object().unwrap();
        let parties = format!("{feature}: {players}");
        for (role, label) in [
            ("Group", count_label),
            ("Button", unlink),
            ("Group", feature),
            ("Group", parties.as_str()),
        ] {
            assert!(
                nodes
                    .values()
                    .any(|n| n["aria"]["role"] == role && n["aria"]["label"] == label),
                "missing {role} {label}"
            );
        }
    }
}

#[gpui::test]
fn switching_off_linear_hides_but_preserves_its_fields(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1200.), px(1600.)));
    cx.update(|_, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            let id = "intiface.0.0";
            let mut output = new_output(id);
            output["linear"] = json!({"maxv": 2.5});
            app.change(|c| c["outputs"] = json!([output]), cx);
            app.snap.views.intiface.outputs.insert(
                id.into(),
                OutputSnapshot {
                    selection: json!({
                        "device":{"DeviceName":"Dual"},
                        "feature":{"Output":{"Position":{},"Oscillate":{}}}
                    })
                    .into(),
                    ..Default::default()
                },
            );
            app.expand_panels(&["/outputs/0", "/outputs/0/linear"]);
        });
    });
    for linear in [true, false, true] {
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.change(|c| c["outputs"][0]["preferLinear"] = json!(linear), cx);
                assert_eq!(app.config.data["outputs"][0]["linear"]["maxv"], 2.5);
            });
            window.draw(cx).clear(cx);
        });
        assert!(
            cx.debug_bounds("accordion-/outputs/0/preferLinear")
                .is_some()
        );
        assert_eq!(
            cx.debug_bounds("accordion-/outputs/0/linear").is_some(),
            linear
        );
    }
}

#[gpui::test]
fn launching_again_activates_the_existing_window(cx: &mut TestAppContext) {
    use crate::instance::Instance;

    let (dir, view, cx) = test_desktop(cx);
    let primary = Instance::acquire(dir.path()).unwrap().unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.start_polling(move || primary.focus_requested(), cx);
        });
    });
    cx.deactivate_window();
    cx.update(|_, cx| assert!(cx.active_window().is_none()));
    assert!(Instance::acquire(dir.path()).unwrap().is_none());
    cx.executor().advance_clock(Duration::from_millis(110));
    cx.run_until_parked();
    cx.update(|window, cx| assert_eq!(cx.active_window(), Some(window.window_handle())));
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
            app.start_polling(|| false, cx);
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
