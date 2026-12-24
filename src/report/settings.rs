//! What one resource records about itself, in the reader's words.
//!
//! `data/reference_fields.toml` names the settings worth reading first and
//! what must never be printed. Everything else a resource records follows,
//! named from its path in the payload.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

use crate::labels::{Labels, fill};
use crate::model::{Resource, azure_values, normalize_arm_id, short_name, truncate};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FieldPack {
    pub fields: Vec<Field>,
    register: Register,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Field {
    pub label: String,
    pub paths: Vec<String>,
    #[serde(default)]
    pub count: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {
    secret_names: Vec<String>,
    secret_values: Vec<String>,
    branches: Vec<String>,
    identifiers: Vec<String>,
    restated: Vec<String>,
    catalogue: Vec<String>,
    acronyms: Vec<String>,
}

pub(super) static FIELDS: LazyLock<FieldPack> = LazyLock::new(|| {
    toml::from_str(include_str!("../../data/reference_fields.toml"))
        .expect("the embedded reference field pack is validated by unit tests")
});

/// Objects inside objects are followed this far. Anything deeper is a
/// document of its own.
const DEPTH: usize = 3;
/// Longer than any list of addresses Azure gives one resource. Past it a value
/// is a document, and is cut with an ellipsis to say so.
const LONGEST: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub label: String,
    pub value: String,
    /// The normalized id of the resource the value names.
    pub target: Option<String>,
    /// Set for a yes or no that the pack does not single out. There are many
    /// of these, and they read best gathered into two lines.
    pub minor: Option<bool>,
}

impl Setting {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            target: None,
            minor: None,
        }
    }
}

/// What Azure reports once a change has gone through, which is nearly always.
const SETTLED: &str = "succeeded";

/// Every setting worth printing: where it runs, what it is, the settings the
/// pack names, then the rest by name. Tags are not among them, and nor is a
/// provisioning state that says only that nothing is wrong.
pub fn all(resource: &Resource, labels: &Labels) -> Vec<Setting> {
    let words = &labels.report.settings;
    let mut settings = Vec::new();
    if let Some(location) = &resource.location {
        settings.push(Setting::new(
            &words.region,
            azure_values::display_location(location),
        ));
    }
    if let Some(kind) = resource.kind.as_deref().filter(|kind| !kind.is_empty()) {
        settings.push(Setting::new(
            &words.kind,
            azure_values::display_kind(&resource.azure_type, kind),
        ));
    }
    if let Some(sku) = &resource.sku {
        let parts: BTreeSet<_> = ["name", "tier", "size", "capacity"]
            .into_iter()
            .enumerate()
            .filter_map(|(order, key)| Some((order, plain(sku.get(key)?)?)))
            .collect();
        let mut seen = BTreeSet::new();
        let parts: Vec<_> = parts
            .into_iter()
            .map(|(_, value)| value)
            .filter(|value| seen.insert(value.to_ascii_lowercase()))
            .collect();
        if !parts.is_empty() {
            settings.push(Setting::new(&words.sku, parts.join(" · ")));
        }
    }
    if let Some(identity) = resource
        .identity
        .as_ref()
        .and_then(|value| value.get("type"))
        .and_then(plain)
        .filter(|kind| !kind.eq_ignore_ascii_case("none"))
    {
        settings.push(Setting::new(&words.identity, identity));
    }
    let Some(properties) = &resource.properties else {
        return settings;
    };
    let mut named = BTreeSet::new();
    for field in &FIELDS.fields {
        let Some((path, value)) = field
            .paths
            .iter()
            .find_map(|path| Some((path, properties.pointer(path)?)))
        else {
            continue;
        };
        if path == "/provisioningState"
            && value
                .as_str()
                .is_some_and(|state| state.eq_ignore_ascii_case(SETTLED))
        {
            named.insert(path.to_ascii_lowercase());
            continue;
        }
        let value = if field.count {
            value
                .as_array()
                .map(|items| Setting::new("", items.len().to_string()))
        } else {
            read(value, labels)
        };
        if let Some(mut setting) = value {
            setting.label.clone_from(&words.fields[&field.label]);
            named.insert(path.to_ascii_lowercase());
            settings.push(setting);
        }
    }
    let mut rest = Vec::new();
    walk(properties, "", &[], labels, &named, &mut rest);
    settings.extend(shortened(rest, labels));
    settings
}

/// Settings by name, each under the nearest group it sits in. The whole path
/// is written out only where that would leave two with one name.
fn shortened(found: Vec<(Vec<String>, String, Setting)>, labels: &Labels) -> Vec<Setting> {
    let within = |groups: &[String], name: &str| {
        groups.iter().rev().fold(name.to_owned(), |name, group| {
            fill(
                &labels.report.settings.within,
                &[("group", group), ("name", &uncapitalised(&name))],
            )
        })
    };
    let nearest =
        |groups: &[String], name: &str| within(&groups[groups.len().saturating_sub(1)..], name);
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    for (groups, name, _) in &found {
        *uses.entry(nearest(groups, name)).or_default() += 1;
    }
    let mut settings: Vec<Setting> = found
        .into_iter()
        .map(|(groups, name, mut setting)| {
            let short = nearest(&groups, &name);
            setting.label = if uses[&short] > 1 {
                within(&groups, &name)
            } else {
                short
            };
            setting
        })
        .collect();
    settings.sort_by(|a, b| a.label.cmp(&b.label).then_with(|| a.value.cmp(&b.value)));
    settings
}

/// Tags as people wrote them, by key. Azure's own `hidden-` ones are not
/// theirs.
pub fn tags(resource: &Resource) -> Vec<String> {
    let mut tags: Vec<_> = resource
        .tags
        .as_ref()
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(key, _)| !key.starts_with("hidden-") && !secret_name(key))
        .filter_map(|(key, value)| {
            let value = plain(value).unwrap_or_default();
            (!secret_value(&value)).then(|| format!("{key}: {value}"))
        })
        .collect();
    tags.sort();
    tags
}

fn walk(
    value: &Value,
    path: &str,
    groups: &[String],
    labels: &Labels,
    named: &BTreeSet<String>,
    out: &mut Vec<(Vec<String>, String, Setting)>,
) {
    let Some(object) = value.as_object() else {
        return;
    };
    let rules = &FIELDS.register;
    for (key, value) in object {
        let lower = key.to_ascii_lowercase();
        let path = format!("{path}/{lower}");
        if named.contains(&path)
            || rules.catalogue.contains(&path)
            || rules.branches.contains(&lower)
            || rules.identifiers.contains(&lower)
            || (groups.is_empty() && rules.restated.contains(&lower))
        {
            continue;
        }
        let name = words_of(key);
        if value.is_object() {
            if groups.len() + 1 < DEPTH {
                let mut groups = groups.to_vec();
                groups.push(name);
                walk(value, &path, &groups, labels, named, out);
            }
            continue;
        }
        // A yes or no gives nothing away, whatever it is about.
        if secret_name(&lower) && !value.is_boolean() {
            continue;
        }
        let Some(mut setting) = read(value, labels) else {
            continue;
        };
        setting.minor = value.as_bool();
        // "Subnet: ID" says no more than "Subnet" once the id is a name.
        let (name, groups) = match groups.split_last() {
            Some((last, outer)) if lower == "id" => (last.clone(), outer),
            _ => (name, groups),
        };
        if lower.ends_with("location") {
            setting.value = azure_values::display_location(&setting.value).into_owned();
        }
        let name = match value.as_u64().filter(|_| lower.ends_with("bytes")) {
            Some(bytes) => {
                setting.value = size(bytes);
                name.trim_end_matches(" bytes").to_owned()
            }
            None => name,
        };
        out.push((groups.to_vec(), name, setting));
    }
}

/// Bytes in the largest unit that keeps a whole number or one decimal place.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let text = format!("{value:.1}");
    format!("{} {}", text.trim_end_matches(".0"), UNITS[unit])
}

fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    FIELDS
        .register
        .secret_names
        .iter()
        .any(|part| name.contains(part))
}

fn secret_value(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    FIELDS
        .register
        .secret_values
        .iter()
        .any(|part| value.contains(part))
}

/// A value on its own, or `None` for one that says nothing or must not be
/// printed.
fn read(value: &Value, labels: &Labels) -> Option<Setting> {
    let words = &labels.report.settings;
    if let Some(on) = value.as_bool() {
        return Some(Setting::new("", if on { &words.yes } else { &words.no }));
    }
    if let Some(items) = value.as_array()
        && items.iter().any(|item| item.is_object() || item.is_array())
    {
        return Some(Setting::new(
            "",
            fill(words.items.pick(items.len()), &[("count", &items.len())]),
        ));
    }
    if let Some([only]) = value.as_array().map(Vec::as_slice) {
        return read(only, labels);
    }
    if let Some(items) = value.as_array() {
        let ids: Vec<_> = items.iter().filter_map(Value::as_str).collect();
        if !ids.is_empty() && ids.iter().all(|id| is_arm_id(id)) {
            let names: Vec<_> = ids.iter().map(|id| short_name(id)).collect();
            return Some(Setting::new("", truncate(&names.join(", "), LONGEST)));
        }
    }
    let text = plain(value)?;
    if secret_value(&text) {
        return None;
    }
    if is_arm_id(&text) {
        return Some(Setting {
            target: Some(normalize_arm_id(&text)),
            ..Setting::new("", short_name(&text))
        });
    }
    if text.contains('T')
        && let Ok(time) = chrono::DateTime::parse_from_rfc3339(&text)
    {
        return Some(Setting::new(
            "",
            time.to_utc().format(&words.moment).to_string(),
        ));
    }
    Some(Setting::new("", truncate(&text, LONGEST)))
}

/// Whether the text is one resource id. A name can hold spaces, so only an id
/// that never gets as far as a provider has to be free of them.
fn is_arm_id(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("/subscriptions/")
        && (lower.contains("/providers/") || !text.contains(char::is_whitespace))
        && lower.matches("/subscriptions/").count() == 1
}

fn plain(value: &Value) -> Option<String> {
    let text = match value {
        // On one line: a file kept in a setting is not laid out here.
        Value::String(text) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Value::Number(number) => number.to_string(),
        Value::Bool(on) => on.to_string(),
        Value::Array(items) => items
            .iter()
            .filter_map(plain)
            .collect::<Vec<_>>()
            .join(", "),
        Value::Null | Value::Object(_) => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// `supportsHttpsTrafficOnly` as `Supports HTTPS traffic only`.
fn words_of(key: &str) -> String {
    let letters: Vec<char> = key.chars().collect();
    let mut pieces: Vec<String> = Vec::new();
    let mut piece = String::new();
    for (index, letter) in letters.iter().enumerate() {
        if matches!(letter, '_' | '-' | ' ' | '.') {
            if !piece.is_empty() {
                pieces.push(std::mem::take(&mut piece));
            }
            continue;
        }
        let before = index.checked_sub(1).map(|at| letters[at]);
        let after = letters.get(index + 1);
        let starts = before.is_some_and(|before| {
            if letter.is_uppercase() {
                !before.is_uppercase() || after.is_some_and(|after| after.is_lowercase())
            } else {
                letter.is_ascii_digit() && before.is_lowercase()
            }
        });
        if starts && !piece.is_empty() {
            pieces.push(std::mem::take(&mut piece));
        }
        piece.push(*letter);
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    let mut words: Vec<String> = Vec::new();
    let mut at = 0;
    while at < pieces.len() {
        // `MBps` and `IPv4` split at their capitals, so look for the longest
        // run that is one known word.
        let known = (1..=3.min(pieces.len() - at)).rev().find_map(|length| {
            let joined = pieces[at..at + length].concat();
            FIELDS
                .register
                .acronyms
                .iter()
                .find(|word| word.eq_ignore_ascii_case(&joined))
                .map(|word| (length, word.clone()))
        });
        let (length, word) = known.unwrap_or_else(|| (1, pieces[at].to_lowercase()));
        words.push(word);
        at += length;
    }
    let text = words.join(" ");
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

/// The first word in lower case, unless it is written in capitals.
fn uncapitalised(text: &str) -> String {
    let first = text.split(' ').next().unwrap_or_default();
    if first.chars().filter(|letter| letter.is_uppercase()).count() > 1 {
        return text.to_owned();
    }
    let mut letters = text.chars();
    match letters.next() {
        Some(letter) => letter.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn with(properties: Value) -> Resource {
        Resource {
            id: "/subscriptions/s/resourcegroups/rg/providers/x/y/a".into(),
            display_id: "/subscriptions/s/resourceGroups/rg/providers/X/y/A".into(),
            name: "A".into(),
            azure_type: "x/y".into(),
            kind: None,
            location: None,
            resource_group: Some("rg".into()),
            subscription_id: "s".into(),
            tags: None,
            sku: None,
            identity: None,
            properties: Some(properties),
        }
    }

    fn printed(properties: Value) -> Vec<(String, String)> {
        all(&with(properties), &Labels::default())
            .into_iter()
            .map(|setting| (setting.label, setting.value))
            .collect()
    }

    #[test]
    fn unit_field_pack_has_labels_unique_keys_and_valid_paths() {
        let labels = Labels::default();
        let mut seen = std::collections::BTreeSet::new();
        for field in &FIELDS.fields {
            assert!(seen.insert(&field.label));
            assert!(labels.report.settings.fields.contains_key(&field.label));
            assert!(!field.paths.is_empty());
            assert!(field.paths.iter().all(|path| path.starts_with('/')));
        }
    }

    #[test]
    fn unit_words_of_reads_a_setting_name_as_a_phrase() {
        for (key, words) in [
            ("supportsHttpsTrafficOnly", "Supports HTTPS traffic only"),
            ("diskMBpsReadWrite", "Disk MBps read write"),
            ("diskIOPSReadWrite", "Disk IOPS read write"),
            ("Application_Type", "Application type"),
            ("networkAcls", "Network ACLs"),
            ("publicIPv4", "Public IPv4"),
            ("allowPort25Out", "Allow port 25 out"),
            ("Ver", "Ver"),
        ] {
            assert_eq!(words_of(key), words);
        }
    }

    #[test]
    fn unit_all_puts_named_settings_first_and_prints_each_once() {
        let rows = printed(json!({
            "accessTier": "Hot",
            "apple": 3,
            "minimumTlsVersion": "TLS1_2",
            "networkAcls": {"defaultAction": "Deny", "bypass": "AzureServices"}
        }));

        let labels: Vec<&str> = rows.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(rows.len(), 5, "{rows:?}");
        assert_eq!(&labels[3..], ["Apple", "Network ACLs: bypass"]);
    }

    #[test]
    fn unit_all_leaves_out_secrets_scripts_and_internal_identifiers() {
        let rows = printed(json!({
            "ConnectionString": "InstrumentationKey=abc",
            "InstrumentationKey": "abc",
            "endpoint": "https://a.example.com/?sv=1&sig=abc",
            "resourceGuid": "abc",
            "settings": {"commandToExecute": "abc", "harmless": "abc"},
            "definition": {"actions": "abc"},
            "nested": {"adminPassword": "abc", "disablePasswordAuthentication": true}
        }));

        assert_eq!(
            rows,
            [(
                "Nested: disable password authentication".to_owned(),
                "Yes".to_owned()
            )]
        );
    }

    #[test]
    fn unit_all_names_what_an_id_points_at_and_counts_lists_of_objects() {
        let id = "/subscriptions/S/resourceGroups/rg/providers/Microsoft.Web/serverfarms/Plan";
        let settings = all(
            &with(json!({"farm": id, "slots": [{"a": 1}, {"a": 2}], "empty": []})),
            &Labels::default(),
        );

        assert_eq!(settings.len(), 2, "{settings:?}");
        assert_eq!(settings[0].value, "Plan");
        assert_eq!(settings[0].target, Some(normalize_arm_id(id)));
        assert_eq!(settings[1].value, "2 items");
    }

    #[test]
    fn unit_all_names_a_resource_whose_name_has_spaces() {
        let id = "/subscriptions/S/resourceGroups/rg/providers/x/groups/Service desk";
        let settings = all(
            &with(json!({"one": [id], "two": [id, id]})),
            &Labels::default(),
        );

        assert_eq!(settings[0].value, "Service desk");
        assert_eq!(settings[0].target, Some(normalize_arm_id(id)));
        assert_eq!(settings[1].value, "Service desk, Service desk");
    }

    #[test]
    fn unit_all_writes_out_a_timestamp_and_keeps_an_odd_one() {
        let rows = printed(json!({"made": "2026-12-19T17:53:00Z", "never": "Tomorrow"}));

        assert_eq!(rows[0].1, "19 December 2026, 17:53 UTC");
        assert_eq!(rows[1].1, "Tomorrow");
    }

    #[test]
    fn unit_all_marks_a_yes_or_no_the_pack_does_not_single_out() {
        let settings = all(
            &with(json!({
                "provisioningState": "Succeeded",
                "httpsOnly": true,
                "isXenon": false,
                "subnet": {"id": "/subscriptions/s/resourceGroups/rg/providers/n/v/a/subnets/B"}
            })),
            &Labels::default(),
        );

        let rows: Vec<_> = settings
            .iter()
            .map(|s| (s.label.as_str(), s.value.as_str(), s.minor))
            .collect();
        assert_eq!(rows.len(), 3, "a settled state is not news: {rows:?}");
        assert_eq!((rows[0].1, rows[0].2), ("Yes", None));
        assert_eq!(rows[1], ("Is xenon", "No", Some(false)));
        assert_eq!(rows[2], ("Subnet", "B", None));
    }

    #[test]
    fn unit_all_writes_the_whole_path_only_where_two_would_share_a_name() {
        let rows = printed(json!({
            "outer": {"inner": {"mode": "a"}},
            "one": {"web": {"port": 1}},
            "two": {"web": {"port": 2}}
        }));

        let labels: Vec<&str> = rows.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels, ["Inner: mode", "One: web: port", "Two: web: port"]);
    }

    #[test]
    fn unit_all_reads_sizes_and_places_for_people() {
        let rows = printed(json!({
            "maxSizeBytes": 53687091200u64,
            "secondaryLocation": "ukwest",
            "name": "a",
            "file": "a:\n  - b"
        }));

        let row = |label: &str, value: &str| (label.to_owned(), value.to_owned());
        assert_eq!(
            rows,
            [
                row("File", "a: - b"),
                row("Max size", "50 GB"),
                row("Secondary location", "UK West"),
            ]
        );
    }

    #[test]
    fn unit_tags_leave_out_hidden_ones_and_secrets() {
        let mut resource = with(json!({}));
        resource.tags = Some(json!({"env": "prod", "hidden-link": "x", "apiKey": "x", "App": "a"}));

        assert_eq!(tags(&resource), ["App: a", "env: prod"]);
    }
}
