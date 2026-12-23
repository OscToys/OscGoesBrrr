//! Convert text drafts to values in the on-disk settings format.
use serde_json::{Value as V, json};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum FieldRole {
    Identifier,
    OptionalNumber,
    RequiredText,
    OptionalOnSurface,
    Optional,
}

pub(super) fn write_field(c: &mut V, role: FieldRole, path: &str, value: &str) {
    let value = value.trim();
    let Some((parent, key)) = path.rsplit_once('/') else {
        return;
    };
    if role == FieldRole::OptionalNumber {
        if let Some((base, group)) = parent.rsplit_once('/')
            && let Some(output) = c.pointer_mut(base)
        {
            if value.is_empty() {
                if let Some(o) = output[group].as_object_mut() {
                    o.remove(key);
                }
            } else if let Ok(v) = value.parse::<f64>()
                && v.is_finite()
            {
                output[group][key] = json!(v)
            }
        }
    } else if let Some(node) = c.pointer_mut(parent) {
        if let Ok(i) = key.parse::<usize>() {
            if let Some(dst) = node.get_mut(i) {
                let value = if role == FieldRole::Identifier {
                    value.replace(|c: char| c == ',' || c.is_whitespace(), "")
                } else {
                    value.to_owned()
                };
                *dst = json!(value);
            }
        } else if value.is_empty() && role != FieldRole::RequiredText {
            if let Some(obj) = node.as_object_mut() {
                obj.remove(key);
            }
        } else {
            node[key] = json!(value)
        }
    }
}

#[test]
fn field_rules_preserve_the_shared_config_format() {
    let mut c = json!({"output":{"linear":{"maxv":2}},"filter":{"include":[""]},"oscProxy":[""],"parameter":"Old","optional":"Old"});
    write_field(
        &mut c,
        FieldRole::OptionalNumber,
        "/output/linear/maxv",
        "NaN",
    );
    assert_eq!(c["output"]["linear"]["maxv"], 2);
    write_field(
        &mut c,
        FieldRole::OptionalNumber,
        "/output/linear/maxv",
        " 3.5 ",
    );
    assert_eq!(c["output"]["linear"]["maxv"], 3.5);
    write_field(&mut c, FieldRole::OptionalNumber, "/output/linear/maxv", "");
    assert_eq!(c["output"]["linear"], json!({}));
    write_field(&mut c, FieldRole::Identifier, "/filter/include/0", " a, b ");
    write_field(&mut c, FieldRole::Optional, "/oscProxy/0", " a, b ");
    assert_eq!(c["filter"]["include"][0], "ab");
    assert_eq!(c["oscProxy"][0], "a, b");
    write_field(&mut c, FieldRole::RequiredText, "/parameter", " ");
    write_field(&mut c, FieldRole::Optional, "/optional", " ");
    assert_eq!(c["parameter"], "");
    assert!(c.get("optional").is_none());
}
