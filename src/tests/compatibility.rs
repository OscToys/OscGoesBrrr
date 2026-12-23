use super::{configured, fixture};
use crate::{
    config::defaults,
    plugins::{
        intiface::{config::new_output, devices::devices},
        links::new_link,
        vrchat::config::{PARAM, PLUG, SOCKET, TOUCH},
    },
    runtime::{Inputs, Settings},
    storage::{Document, DocumentKind},
};
use serde_json::{Value as V, json};
use std::time::{Duration, Instant};

fn reference_data() -> V {
    // Captured from revision 9035252 before retiring the previous implementation.
    serde_json::from_str(include_str!("../../tests/fixtures/compatibility.json")).unwrap()
}

#[test]
fn settings_and_device_history_are_compatible() {
    let reference = reference_data();
    assert_eq!(defaults(), reference["defaults"]);
    assert_eq!(new_output("0")["links"], reference["links"]);
    let mut configs = vec![defaults()];
    let mut current = defaults();
    current["outputs"] = json!([new_output("intiface.0.0")]);
    current["plugins"]["vrchat"]["maxLevelParam"] = json!("日本語");
    current["plugins"]["private"] = json!({"version":77,"unknown":[true]});
    current["outputs"][0]["links"]
        .as_array_mut()
        .unwrap()
        .push(json!({"plugin":"private","kind":"unavailable","saved":123}));
    configs.push(current);
    for version in 1..=4 {
        for flags in 0..8 {
            let own = flags & 1 != 0;
            let others = flags & 2 != 0;
            let mut links = vec![];
            for k in [PLUG, SOCKET, TOUCH] {
                let mut l =
                    json!({"kind":k,"filter":{"include":["Test"],"exclude":[]},"mutators":[]});
                if flags & 4 != 0 {
                    l["mutators"] = json!([{"kind":"motionBased"}])
                }
                if version == 1 {
                    l["touchSelf"] = json!(own);
                    l["touchOthers"] = json!(others);
                    l["penSelf"] = json!(own);
                    l["penOthers"] = json!(others);
                    l["frotOthers"] = json!(others);
                } else {
                    l["ownHands"] = json!(own);
                    l["otherHands"] = json!(others);
                    if k != TOUCH {
                        l[if k == PLUG { "mySockets" } else { "myPlugs" }] = json!(own);
                        l["otherPlugs"] = json!(others);
                        l["otherSockets"] = json!(others);
                    }
                }
                links.push(l);
            }
            links.extend([
                json!({"kind":PARAM,"parameter":"A","mutators":[{"kind":"motionBased"}]}),
                json!({"kind":"constant","level":0.1}),
                json!({"kind":"systemAudio","mutators":[{"kind":"scale","scale":2}]}),
            ]);
            configs.push(json!({
                "version":version,
                "intifaceAddress":"192.168.1.2",
                "useIntifaceMdns":true,
                "useOscQuery":false,
                "oscProxy":["9000","9001","9100","192.168.1.1:9001",""],
                "outputs":[{"id":"intiface.0.0","links":links},{"id":"intiface.imported.1","links":[]}]
            }));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let expected = reference["expected"].as_array().unwrap();
    assert_eq!(configs.len(), expected.len());
    for (i, c) in configs.iter().enumerate() {
        std::fs::write(dir.path().join("config.json"), c.to_string()).unwrap();
        let mut d = Document::open(dir.path(), DocumentKind::Config);
        assert!(!d.invalid, "{:?}", d.error);
        assert!(d.flush());
        assert_eq!(*d.data, expected[i], "Fixture {i}");
        d.reload();
        assert_eq!(*d.data, expected[i], "Reloaded fixture {i}");
    }
    let linear = devices(
        &fixture(json!({"HwPositionWithDuration":{"Value":[0,99]}})),
        &Settings::new(&configured(new_link(PARAM))),
    )
    .unwrap()
    .remove(0);
    let history = json!({"version":1,"deviceHistory":{"intiface.0.0":{"firstSeen":1,"lastSeen":2,"intiface":linear.selection.as_ref()}}});
    let mut h = Document::open(dir.path(), DocumentKind::History);
    h.edit(history.clone()).unwrap();
    assert!(h.flush());
    h.reload();
    assert_eq!(*h.data, history);
    assert_eq!(history, reference["history"]);
}

#[test]
fn position_and_rotation_match_reference_frames() {
    let reference = reference_data();
    let mut param = new_link(PARAM);
    param["parameter"] = json!("T");
    let config = Settings::new(&configured(param));
    let mut linear = devices(
        &fixture(json!({"HwPositionWithDuration":{"Value":[0,99]}})),
        &config,
    )
    .unwrap()
    .remove(0);
    let mut touch = new_link(TOUCH);
    touch["mutators"] = json!([{"kind":"deadZone","level":0.15},{"kind":"scale","scale":1.25}]);
    let rotation = Settings::new(&configured(touch));
    let mut rotate = devices(&fixture(json!({"Rotate":{"Value":[-100,100]}})), &rotation)
        .unwrap()
        .remove(0);
    let mut frames = vec![];
    let mut time = Instant::now();
    let mut inputs = Inputs::default();
    inputs.osc.received_packet();
    inputs.osc.bulk = true;
    for i in 0..300 {
        let value = if i % 100 < 55 {
            ((i * 73) % 101) as f64 / 100.
        } else {
            0.
        };
        let dt = if i == 0 { 250 } else { 45 + i % 40 };
        time += Duration::from_millis(dt);
        inputs.osc.avatar.set("T", json!(value));
        inputs.osc.avatar.set("OGB/Touch/Test/Others", json!(value));
        linear.update(&config, &inputs, time);
        rotate.update(&rotation, &inputs, time);
        frames.push([linear.level, rotate.level]);
    }
    assert_eq!(frames.len(), reference["frames"].as_array().unwrap().len());
    for (i, pair) in frames.iter().enumerate() {
        for (j, val) in pair.iter().enumerate() {
            assert!(
                (val - reference["frames"][i][j].as_f64().unwrap()).abs() < 1e-9,
                "Frame {i}, output {j}"
            );
        }
    }
}
