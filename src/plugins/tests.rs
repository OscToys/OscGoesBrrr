use super::*;
use std::collections::HashSet;

#[test]
fn registered_plugins_have_unique_ids_and_own_their_links() {
    let mut ids = HashSet::new();
    for plugin in ALL {
        let id = plugin.id();
        assert!(!id.is_empty() && ids.insert(id), "Invalid plugin ID {id}");
        let mut settings = plugin.defaults();
        assert_eq!(settings["version"], plugin.version());
        plugin
            .configure(&mut settings, true, &mut PluginSettings::default())
            .unwrap();
        if let Some(output) = plugin.output() {
            assert_eq!(output.id(), id);
        }
        for kind in plugin.links() {
            assert_eq!(kind.input.id(), id);
        }
    }
}

#[test]
fn plugin_translations_do_not_collide_and_cover_each_menu_entry() {
    for japanese in [false, true] {
        let mut keys = HashSet::new();
        for plugin in ALL {
            let strings: serde_json::Map<String, V> =
                serde_json::from_str(plugin.locale(japanese)).unwrap();
            for kind in plugin.links() {
                assert!(
                    strings.get(kind.label).is_some_and(V::is_string),
                    "Missing {}",
                    kind.label
                );
            }
            for key in strings.keys() {
                assert!(keys.insert(key.clone()), "Duplicate translation {key}");
            }
        }
    }
}
