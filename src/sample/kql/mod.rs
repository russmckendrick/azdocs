//! Just enough of the Kusto Query Language to answer the built-in query pack
//! from rows held in memory.
//!
//! The sample estate is described as Azure resources, and azdocs's own checks
//! decide what is wrong with it. That keeps a finding true to the resource it
//! names, and means a new query reaches the sample without anyone writing rows
//! for it. This is not a general engine: anything the pack does not use is an
//! error that names what is missing, and `unit_every_builtin_query_runs` says
//! so before a release does.

mod eval;
mod lex;
mod parse;

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};

pub use crate::error::KqlError;

pub type Row = Map<String, Value>;

/// What the queries read: Resource Graph's tables by lowercase name, and the
/// moment `now()` stands for.
pub struct Tables<'a> {
    pub rows: &'a BTreeMap<String, Vec<Row>>,
    pub now: DateTime<Utc>,
}

pub fn run(source: &str, tables: &Tables<'_>) -> Result<Vec<Value>, KqlError> {
    let pipeline = parse::parse(source)?;
    Ok(eval::run(&pipeline, tables)?
        .into_iter()
        .map(Value::Object)
        .collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer(source: &str) -> Vec<Value> {
        let rows = |value: Value| match value {
            Value::Array(items) => items
                .into_iter()
                .filter_map(|item| match item {
                    Value::Object(row) => Some(row),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let tables = BTreeMap::from([(
            "resources".to_owned(),
            rows(json!([
                {"id": "/b", "name": "b", "type": "vm", "tags": {"env": "prod", "owner": "it"},
                 "properties": {"size": 4, "open": true, "nics": [{"id": "/n1"}, {"id": "/n2"}],
                                "expires": "2026-02-01T00:00:00Z"}},
                {"id": "/a", "name": "a", "type": "vm",
                 "properties": {"size": 12, "nics": [], "expires": "2027-01-01T00:00:00Z"}},
                {"id": "/n1", "name": "n1", "type": "nic", "properties": {}},
            ])),
        )]);
        run(
            source,
            &Tables {
                rows: &tables,
                now: "2026-01-15T00:00:00Z".parse().unwrap(),
            },
        )
        .unwrap()
    }

    #[test]
    fn unit_missing_setting_is_not_true_but_differs_from_true() {
        assert_eq!(
            answer("resources | where properties.open == true | project id"),
            [json!({"id": "/b"})]
        );
        assert_eq!(
            answer("resources | where type == 'vm' and properties.open != true | project id"),
            [json!({"id": "/a"})]
        );
    }

    #[test]
    fn unit_left_outer_join_keeps_unmatched_rows_and_renames_clashes() {
        let found = answer(
            "resources | where type == 'vm' | mv-expand nic = properties.nics
             | project name, id = tostring(nic.id)
             | join kind=leftouter (resources | where type == 'nic' | project id, name) on id
             | order by id asc",
        );

        assert_eq!(
            found,
            [
                json!({"name": "b", "id": "/n1", "id1": "/n1", "name1": "n1"}),
                json!({"name": "b", "id": "/n2"}),
            ]
        );
    }

    #[test]
    fn unit_numbers_sort_as_numbers_and_descend_by_default() {
        let found =
            answer("resources | where type == 'vm' | order by properties.size | project id");

        assert_eq!(found, [json!({"id": "/a"}), json!({"id": "/b"})]);
    }

    #[test]
    fn unit_dates_compare_with_now_and_a_span() {
        let found = answer(
            "resources | extend expiry = todatetime(properties.expires)
             | where isnotnull(expiry) and expiry <= now() + 30d | project id",
        );

        assert_eq!(found, [json!({"id": "/b"})]);
    }

    #[test]
    fn unit_missing_list_keeps_its_row_and_an_empty_one_does_not() {
        // `/n1` has no list at all, and `/a` has one with nothing in it.
        let found = answer(
            "resources | mv-expand nic = properties.nics
             | project id, nic = tostring(nic.id) | order by id asc",
        );

        assert_eq!(
            found,
            [
                json!({"id": "/b", "nic": "/n1"}),
                json!({"id": "/b", "nic": "/n2"}),
                json!({"id": "/n1", "nic": ""}),
            ]
        );
    }

    #[test]
    fn unit_tag_bags_expand_to_one_row_per_key() {
        let found = answer(
            "resources | project tags | mv-expand tags
             | extend tagKey = tostring(bag_keys(tags)[0])
             | where isnotempty(tagKey)
             | summarize taggedCount = count() by tagKey | order by tagKey asc",
        );

        assert_eq!(
            found,
            [
                json!({"tagKey": "env", "taggedCount": 1}),
                json!({"tagKey": "owner", "taggedCount": 1}),
            ]
        );
    }

    #[test]
    fn unit_unknown_functions_are_named_not_ignored() {
        let err = run(
            "resources | extend x = parse_json(name)",
            &Tables {
                rows: &BTreeMap::from([(
                    "resources".to_owned(),
                    vec![Map::from_iter([("name".to_owned(), json!("a"))])],
                )]),
                now: Utc::now(),
            },
        )
        .unwrap_err();

        assert!(err.to_string().contains("parse_json"), "{err}");
    }
}
