//! Placeholders. `{name}` is a value in scope; `{id:vnet-hub}` is worked out
//! once every resource is known.

use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value};

use super::config::Values;
use crate::error::SampleError;

fn plain() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"\{([A-Za-z_][A-Za-z0-9_]*)\}").expect("a literal pattern is valid")
    })
}

fn worked_out() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r"\{([a-z]+):([^{}]*)\}").expect("a literal pattern is valid"))
}

pub fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Fill `{name}` everywhere in a value, keys included. A string that is only a
/// placeholder takes the value as it is, so a number stays a number.
pub fn values(value: &Value, scope: &Values, entry: &str) -> Result<Value, SampleError> {
    each_text(value, &mut |source| {
        let mut current = source.to_owned();
        // A value may itself hold a placeholder, but not without end.
        for _ in 0..8 {
            if let Some(whole) = plain()
                .captures(&current)
                .filter(|found| found[0].len() == current.len())
            {
                let value = find(scope, &whole[1], entry)?;
                match value {
                    Value::String(text) => {
                        current.clone_from(text);
                        continue;
                    }
                    Value::Array(_) | Value::Object(_) => return values(value, scope, entry),
                    other => return Ok(other.clone()),
                }
            }
            if !plain().is_match(&current) {
                return Ok(Value::String(current));
            }
            let mut failed = None;
            current = plain()
                .replace_all(&current, |found: &Captures<'_>| {
                    find(scope, &found[1], entry).map_or_else(
                        |err| {
                            failed = Some(err);
                            String::new()
                        },
                        text,
                    )
                })
                .into_owned();
            if let Some(err) = failed {
                return Err(err);
            }
        }
        Err(SampleError::Entry {
            entry: entry.to_owned(),
            problem: format!("`{source}` never stops being a placeholder"),
        })
    })
}

pub fn string(source: &str, scope: &Values, entry: &str) -> Result<String, SampleError> {
    Ok(text(&values(
        &Value::String(source.to_owned()),
        scope,
        entry,
    )?))
}

fn find<'a>(scope: &'a Values, name: &str, entry: &str) -> Result<&'a Value, SampleError> {
    scope.get(name).ok_or_else(|| SampleError::Entry {
        entry: entry.to_owned(),
        problem: format!("nothing is called `{{{name}}}` here"),
    })
}

/// Fill `{what:about}` everywhere in a value, asking `answer` for each.
pub fn functions(
    value: &Value,
    answer: &mut dyn FnMut(&str, &str) -> Result<String, SampleError>,
) -> Result<Value, SampleError> {
    each_text(value, &mut |source| {
        let mut current = source.to_owned();
        while worked_out().is_match(&current) {
            let mut failed = None;
            current = worked_out()
                .replace_all(&current, |found: &Captures<'_>| {
                    answer(&found[1], &found[2]).unwrap_or_else(|err| {
                        failed = Some(err);
                        String::new()
                    })
                })
                .into_owned();
            if let Some(err) = failed {
                return Err(err);
            }
        }
        Ok(Value::String(current))
    })
}

fn each_text(
    value: &Value,
    fill: &mut dyn FnMut(&str) -> Result<Value, SampleError>,
) -> Result<Value, SampleError> {
    Ok(match value {
        Value::String(source) if source.contains('{') => fill(source)?,
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| each_text(item, fill))
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(bag) => {
            let mut filled = Map::new();
            for (key, item) in bag {
                let key = if key.contains('{') {
                    text(&fill(key)?)
                } else {
                    key.clone()
                };
                filled.insert(key, each_text(item, fill)?);
            }
            Value::Object(filled)
        }
        other => other.clone(),
    })
}

/// Written over a setting to leave it out altogether.
const UNSET: &str = "(unset)";

/// Lay one value over another. Bags merge. A bag over a list changes the
/// members it names, so a patch can say `securityRules = { allow-rdp = ... }`
/// without repeating the other rules. Anything else replaces what was there.
pub fn lay_over(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) => {
            for (key, value) in over {
                if value == UNSET {
                    base.shift_remove(key);
                } else {
                    lay_over(base.entry(key.clone()).or_insert(Value::Null), value);
                }
            }
        }
        (Value::Array(members), Value::Object(over)) => {
            for (name, value) in over {
                let at = members
                    .iter()
                    .position(|member| member.get("name").and_then(Value::as_str) == Some(name));
                match at {
                    Some(at) if value == UNSET => {
                        members.remove(at);
                    }
                    Some(at) => lay_over(&mut members[at], value),
                    None if value == UNSET => {}
                    None => {
                        let mut member = Value::Object(Map::from_iter([(
                            "name".to_owned(),
                            Value::String(name.clone()),
                        )]));
                        lay_over(&mut member, value);
                        members.push(member);
                    }
                }
            }
        }
        (base, over) => {
            *base = Value::Null;
            // Through the arms above, so an `(unset)` inside a new bag goes too.
            if let Value::Object(bag) = over {
                *base = Value::Object(Map::new());
                for (key, value) in bag.iter().filter(|(_, value)| *value != UNSET) {
                    if let Value::Object(base) = base {
                        lay_over(base.entry(key.clone()).or_insert(Value::Null), value);
                    }
                }
            } else {
                *base = without_unset(over);
            }
        }
    }
}

/// A list as written, without the settings its members leave out.
fn without_unset(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(without_unset).collect()),
        Value::Object(bag) => Value::Object(
            bag.iter()
                .filter(|(_, value)| *value != UNSET)
                .map(|(key, value)| (key.clone(), without_unset(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `*` stands for any run of characters; case never matters in Azure names.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<_> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn scope() -> Values {
        let Value::Object(scope) =
            json!({"region": "frc", "size": 128, "name": "st{region}", "zones": ["1", "2"]})
        else {
            unreachable!()
        };
        scope
    }

    #[test]
    fn unit_a_lone_placeholder_keeps_its_type() {
        let filled = values(
            &json!({"size": "{size}", "zones": "{zones}", "name": "{name}01", "id": "{id:vnet-{region}}"}),
            &scope(),
            "test",
        )
        .unwrap();

        assert_eq!(
            filled,
            json!({"size": 128, "zones": ["1", "2"], "name": "stfrc01", "id": "{id:vnet-frc}"})
        );
    }

    #[test]
    fn unit_an_unknown_placeholder_names_itself_and_the_entry() {
        let err = values(&json!("{nope}"), &scope(), "vm-1").unwrap_err();

        assert!(err.to_string().contains("nope"), "{err}");
        assert!(err.to_string().contains("vm-1"), "{err}");
    }

    #[test]
    fn unit_a_patch_reaches_one_member_of_a_list_by_name() {
        let mut rules =
            json!({"rules": [{"name": "web", "port": 443}, {"name": "old", "port": 80}]});

        lay_over(
            &mut rules,
            &json!({"rules": {"web": {"port": 8443}, "old": "(unset)", "rdp": {"port": 3389}}}),
        );

        assert_eq!(
            rules,
            json!({"rules": [{"name": "web", "port": 8443}, {"name": "rdp", "port": 3389}]})
        );
    }

    #[test]
    fn unit_patterns_match_whole_names() {
        for (pattern, name, expected) in [
            ("vm-erp-*", "vm-erp-prod-001", true),
            ("*-frc-*", "vnet-hub-frc-001", true),
            ("st*01", "stsales01", true),
            ("vm-erp", "vm-erp-prod-001", false),
            ("a*a", "a", false),
        ] {
            assert_eq!(matches(pattern, name), expected, "{pattern} against {name}");
        }
    }
}
