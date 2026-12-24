//! From what the files say to one entry per Azure row: sets, parts and
//! defaults spread out, and nothing yet about time.

use serde_json::{Map, Value, json};

use super::config::{Each, EstateFile, Item, ServicesFile, TypeEntry, Values, Was};
use super::{fill, uuid};
use crate::error::SampleError;

/// One row of one table, with what patterns may find it by.
pub(super) struct Entry {
    /// Lowercase and unique.
    pub key: String,
    pub id: String,
    pub table: String,
    pub row: Value,
    pub children: Vec<String>,
    /// Its placeholders, for patches written later.
    pub scope: Values,
    /// Its own key, the parts it came from, and its group, subscription and type.
    belongs: Vec<String>,
}

impl Entry {
    /// Whether adding or removing `pattern` takes this row with it.
    pub fn belongs_to(&self, pattern: &str) -> bool {
        self.belongs.iter().any(|name| fill::matches(pattern, name))
    }

    /// A patch changes the resource it names, not what came along with it.
    pub fn patched_by(&self, was: &Was) -> bool {
        let azure_type = fill::text(&self.row["type"]);
        was.matches.iter().any(|pattern| {
            pattern.strip_prefix("type:").map_or_else(
                || self.named(pattern),
                |pattern| fill::matches(pattern, &azure_type),
            )
        })
    }

    /// Whether `pattern` names this row itself. `vm-web-*` is the machines and
    /// not their extensions, which are named `vm-web-001/extension`. A record's
    /// key ends with the id it is about, whose slashes say nothing.
    fn named(&self, pattern: &str) -> bool {
        let depth = |text: &str| text.split('@').next().unwrap_or(text).matches('/').count();
        depth(pattern) == depth(&self.key) && fill::matches(pattern, &self.key)
    }
}

const RESOURCES: &str = "resources";
const CONTAINERS: &str = "resourcecontainers";

/// The columns a resource may set besides its name and type.
const COLUMNS: &[&str] = &[
    "kind",
    "location",
    "sku",
    "identity",
    "tags",
    "zones",
    "managedBy",
    "plan",
    "properties",
];

pub(super) fn entries(
    estate: &EstateFile,
    services: &ServicesFile,
) -> Result<Vec<Entry>, SampleError> {
    let mut spread = Spread {
        estate,
        services,
        entries: Vec::new(),
    };
    let mut scope = estate.values.clone();
    scope.insert("company".to_owned(), estate.estate.company.clone().into());
    scope.insert("tenant".to_owned(), estate.estate.tenant_id.clone().into());

    spread.containers(&scope);
    for group in &estate.groups {
        for params in spread.each(group.each.as_ref(), &scope, &group.name)? {
            let mut scope = with(&scope, params);
            let name = fill::string(&group.name, &scope, &group.name)?;
            let location = fill::string(&group.location, &scope, &name)?;
            let subscription = fill::string(&group.subscription, &scope, &name)?;
            scope.insert("group".to_owned(), name.clone().into());
            scope.insert("location".to_owned(), location.clone().into());
            spread.subscribe(&mut scope, &subscription, &name)?;
            let tags = fill::values(&Value::Object(group.tags.clone()), &scope, &name)?;
            let id = format!(
                "/subscriptions/{}/resourceGroups/{name}",
                fill::text(&scope["subscription_id"])
            );
            spread.push(
                format!("group:{name}"),
                CONTAINERS,
                json!({
                    "id": id, "name": name, "type": "microsoft.resources/subscriptions/resourcegroups",
                    "location": location, "resourceGroup": name, "tags": tags,
                    "subscriptionId": scope["subscription_id"],
                    "properties": {"provisioningState": "Succeeded"},
                }),
                scope.clone(),
                &[],
                vec![],
            )?;
            scope.insert("group_tags".to_owned(), tags);
            for item in &group.resources {
                spread.item(item, &scope, &[])?;
            }
        }
    }
    for record in &estate.records {
        spread.item(record, &scope, &[])?;
    }
    Ok(spread.entries)
}

struct Spread<'a> {
    estate: &'a EstateFile,
    services: &'a ServicesFile,
    entries: Vec<Entry>,
}

fn with(scope: &Values, more: Values) -> Values {
    let mut scope = scope.clone();
    scope.extend(more);
    scope
}

fn wrong(entry: &str, problem: impl Into<String>) -> SampleError {
    SampleError::Entry {
        entry: entry.to_owned(),
        problem: problem.into(),
    }
}

impl Spread<'_> {
    fn containers(&mut self, scope: &Values) {
        for group in &self.estate.management_groups {
            let id =
                |name: &str| format!("/providers/Microsoft.Management/managementGroups/{name}");
            let parent = group
                .parent
                .as_deref()
                .unwrap_or(&self.estate.estate.tenant_id);
            self.entries.push(Entry {
                key: format!("mg:{}", group.id),
                id: id(&group.id),
                table: CONTAINERS.to_owned(),
                row: json!({
                    "id": id(&group.id), "name": group.id,
                    "type": "microsoft.management/managementgroups",
                    "properties": {
                        "displayName": group.name,
                        "tenantId": self.estate.estate.tenant_id,
                        "details": {"parent": {"id": id(parent)}},
                    },
                }),
                children: Vec::new(),
                scope: scope.clone(),
                belongs: vec![format!("mg:{}", group.id)],
            });
        }
        for subscription in &self.estate.subscriptions {
            let id = uuid(&format!("subscription:{}", subscription.key));
            let mut scope = scope.clone();
            scope.insert("subscription".to_owned(), subscription.key.clone().into());
            scope.insert("subscription_id".to_owned(), id.clone().into());
            scope.insert("name".to_owned(), subscription.name.clone().into());
            let key = format!("subscription:{}", subscription.key.to_lowercase());
            self.entries.push(Entry {
                id: format!("/subscriptions/{id}"),
                table: CONTAINERS.to_owned(),
                row: json!({
                    "id": format!("/subscriptions/{id}"), "name": subscription.name,
                    "type": "microsoft.resources/subscriptions",
                    "subscriptionId": id, "tags": subscription.tags,
                    "properties": {
                        "state": "Enabled",
                        "managementGroupAncestorsChain": [{"name": subscription.management_group}],
                    },
                }),
                children: Vec::new(),
                scope,
                belongs: vec![key.clone()],
                key,
            });
        }
    }

    fn subscribe(&self, scope: &mut Values, key: &str, entry: &str) -> Result<(), SampleError> {
        if !self.estate.subscriptions.iter().any(|s| s.key == key) {
            return Err(wrong(entry, format!("there is no subscription `{key}`")));
        }
        scope.insert("subscription".to_owned(), key.into());
        scope.insert(
            "subscription_id".to_owned(),
            uuid(&format!("subscription:{key}")).into(),
        );
        Ok(())
    }

    /// The scopes an `each` makes: one empty scope when there is none.
    fn each(
        &self,
        each: Option<&Each>,
        scope: &Values,
        entry: &str,
    ) -> Result<Vec<Values>, SampleError> {
        let items = match each {
            None => return Ok(vec![Values::new()]),
            Some(Each::Listed(items)) => items.iter().cloned().map(Value::Object).collect(),
            Some(Each::Named(name)) if name.starts_with('{') => {
                match fill::values(&Value::String(name.clone()), scope, entry)? {
                    Value::Array(items) => items,
                    _ => return Err(wrong(entry, format!("`{name}` is not a list"))),
                }
            }
            Some(Each::Named(name)) => self
                .estate
                .sets
                .get(name)
                .ok_or_else(|| wrong(entry, format!("there is no set `{name}`")))?
                .iter()
                .cloned()
                .map(Value::Object)
                .collect(),
        };
        items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let mut params = match fill::values(&item, scope, entry)? {
                    Value::Object(params) => params,
                    single => Map::from_iter([("item".to_owned(), single)]),
                };
                params.insert("n".to_owned(), (index + 1).into());
                params.insert("nnn".to_owned(), format!("{:03}", index + 1).into());
                Ok(params)
            })
            .collect()
    }

    fn item(&mut self, item: &Item, scope: &Values, parts: &[String]) -> Result<(), SampleError> {
        let label = item
            .name
            .as_deref()
            .or(item.part.as_deref())
            .or(item.azure_type.as_deref())
            .unwrap_or("an entry without a name")
            .to_owned();
        if !item.every.is_empty() {
            return self.for_every(item, &label);
        }
        for params in self.each(item.each.as_ref(), scope, &label)? {
            self.one(item, with(scope, params), parts, &label)?;
        }
        Ok(())
    }

    /// One row about each resource the patterns match, which comes and goes
    /// with that resource.
    fn for_every(&mut self, item: &Item, label: &str) -> Result<(), SampleError> {
        let hits = |entry: &Entry, patterns: &[String]| {
            let kind = format!("type:{}", fill::text(&entry.row["type"]));
            patterns
                .iter()
                .any(|pattern| entry.named(pattern) || fill::matches(pattern, &kind))
        };
        let found: Vec<(Values, Vec<String>)> = self
            .entries
            .iter()
            .filter(|entry| hits(entry, &item.every) && !hits(entry, &item.except))
            .map(|entry| {
                let mut scope = entry.scope.clone();
                scope.insert("target".to_owned(), entry.id.clone().into());
                scope.insert("target_type".to_owned(), entry.row["type"].clone());
                (scope, entry.belongs.clone())
            })
            .collect();
        if found.is_empty() {
            return Err(wrong(label, "its `for` matches nothing"));
        }
        for (scope, belongs) in found {
            for params in self.each(item.each.as_ref(), &scope, label)? {
                self.one(item, with(&scope, params), &belongs, label)?;
            }
        }
        Ok(())
    }

    fn one(
        &mut self,
        item: &Item,
        mut scope: Values,
        parts: &[String],
        label: &str,
    ) -> Result<(), SampleError> {
        if let Some(when) = &item.when {
            let when = fill::values(when, &scope, label)?;
            if matches!(&when, Value::Null | Value::Bool(false))
                || when.as_str().is_some_and(str::is_empty)
                || when.as_array().is_some_and(Vec::is_empty)
            {
                return Ok(());
            }
        }
        let name = item
            .name
            .as_deref()
            .ok_or_else(|| wrong(label, "it needs a name"))
            .and_then(|name| fill::string(name, &scope, label))?;
        match (&item.part, &item.azure_type) {
            (Some(part), None) => self.part(item, part, name, scope, parts),
            (None, Some(azure_type)) => {
                // A record may say which subscription it is in.
                if let Some(key) = item.fields.get("subscription") {
                    let key = fill::text(&fill::values(key, &scope, &name)?);
                    self.subscribe(&mut scope, &key, &name)?;
                }
                if item.table.as_deref().is_some_and(|t| t != RESOURCES) {
                    self.record(item, azure_type, name, scope, parts)
                } else {
                    self.resource(item, azure_type, name, scope, parts)
                }
            }
            _ => Err(wrong(label, "it needs either a `type` or a `part`")),
        }
    }

    fn part(
        &mut self,
        item: &Item,
        part: &str,
        name: String,
        scope: Values,
        parts: &[String],
    ) -> Result<(), SampleError> {
        let services = self.services;
        let definition = services
            .parts
            .get(part)
            .ok_or_else(|| wrong(&name, format!("there is no part `{part}`")))?;
        if let Some(extra) = item
            .fields
            .keys()
            .find(|key| !definition.params.contains_key(*key) && !definition.needs.contains(key))
        {
            return Err(wrong(&name, format!("a `{part}` takes no `{extra}`")));
        }
        if let Some(missing) = definition
            .needs
            .iter()
            .find(|key| !item.fields.contains_key(*key))
        {
            return Err(wrong(&name, format!("a `{part}` needs `{missing}`")));
        }
        let given = match fill::values(&Value::Object(item.fields.clone()), &scope, &name)? {
            Value::Object(given) => given,
            _ => Values::new(),
        };
        let mut inner = with(&scope, given.clone());
        inner.insert("name".to_owned(), name.clone().into());
        // Defaults may use one another in any order, so all of them go in
        // before any is worked out.
        let defaults: Vec<_> = definition
            .params
            .iter()
            .filter(|(key, _)| !given.contains_key(*key))
            .collect();
        for (key, value) in &defaults {
            inner.insert((*key).clone(), (*value).clone());
        }
        let worked_out = defaults
            .iter()
            .map(|(key, value)| Ok(((*key).clone(), fill::values(value, &inner, &name)?)))
            .collect::<Result<Values, SampleError>>()?;
        inner.extend(worked_out);
        let mut parts = parts.to_vec();
        parts.push(name.to_lowercase());
        for item in &definition.items {
            self.item(item, &inner, &parts)?;
        }
        Ok(())
    }

    fn resource(
        &mut self,
        item: &Item,
        azure_type: &str,
        name: String,
        mut scope: Values,
        parts: &[String],
    ) -> Result<(), SampleError> {
        if let Some(key) = item
            .fields
            .keys()
            .find(|key| !COLUMNS.contains(&key.as_str()))
        {
            return Err(wrong(&name, format!("a resource has no `{key}`")));
        }
        let TypeEntry {
            children, fields, ..
        } = self
            .services
            .types
            .get(azure_type)
            .cloned()
            .ok_or_else(|| wrong(&name, format!("services.toml has no `{azure_type}`")))?;

        // Child resources are named `server/database` and typed the same way.
        let (namespace, kinds) = azure_type
            .split_once('/')
            .ok_or_else(|| wrong(&name, "a type is `Provider/kind`"))?;
        let (kinds, names): (Vec<_>, Vec<_>) =
            (kinds.split('/').collect(), name.split('/').collect());
        if kinds.len() != names.len() {
            return Err(wrong(&name, format!("a `{azure_type}` is named otherwise")));
        }
        let path: Vec<String> = kinds
            .iter()
            .zip(&names)
            .map(|(kind, name)| format!("{kind}/{name}"))
            .collect();
        let id = format!(
            "/subscriptions/{}/resourceGroups/{}/providers/{namespace}/{}",
            fill::text(&scope["subscription_id"]),
            fill::text(&scope["group"]),
            path.join("/")
        );
        let short = names.last().copied().unwrap_or_default().to_owned();
        // Inside a part `{name}` is the part's. A type's own settings, and
        // patches written later, always mean the resource.
        let outer = if parts.is_empty() {
            with(
                &scope,
                Map::from_iter([("name".to_owned(), short.clone().into())]),
            )
        } else {
            scope.clone()
        };
        scope.insert("name".to_owned(), short.clone().into());

        let mut row = json!({
            "id": id, "name": short, "type": azure_type.to_lowercase(), "kind": "",
            "location": scope["location"], "resourceGroup": scope["group"],
            "subscriptionId": scope["subscription_id"],
            "tenantId": scope["tenant"], "tags": scope["group_tags"], "managedBy": "",
            "properties": {"provisioningState": "Succeeded"},
        });
        for (layer, scope) in [(&fields, &scope), (&item.fields, &outer)] {
            let layer = fill::values(&Value::Object(layer.clone()), scope, &name)?;
            fill::lay_over(&mut row, &layer);
        }
        let mut belongs = parts.to_vec();
        belongs.push(format!("type:{}", azure_type.to_lowercase()));
        self.push(name.clone(), RESOURCES, row, scope, &belongs, children)
    }

    fn record(
        &mut self,
        item: &Item,
        azure_type: &str,
        name: String,
        mut scope: Values,
        parts: &[String],
    ) -> Result<(), SampleError> {
        if let Some(key) = item
            .fields
            .keys()
            .find(|key| !["subscription", "properties", "kind", "tags"].contains(&key.as_str()))
        {
            return Err(wrong(&name, format!("a record has no `{key}`")));
        }
        scope.insert("record".to_owned(), name.clone().into());
        let id = match &item.id {
            Some(id) => fill::string(id, &scope, &name)?,
            None => format!(
                "{}/providers/{azure_type}/{name}",
                scope.get("subscription_id").map_or_else(String::new, |id| {
                    format!("/subscriptions/{}", fill::text(id))
                })
            ),
        };
        let mut row = json!({
            "id": id, "name": name, "type": azure_type.to_lowercase(),
            "subscriptionId": scope.get("subscription_id"),
            "resourceGroup": scope.get("group"),
        });
        let mut fields = item.fields.clone();
        fields.shift_remove("subscription");
        let fields = fill::values(&Value::Object(fields), &scope, &name)?;
        fill::lay_over(&mut row, &fields);
        let table = item.table.as_deref().unwrap_or(RESOURCES);
        // Two subscriptions may each have a plan called `KeyVaults`.
        let about = scope
            .get("target")
            .or_else(|| scope.get("subscription"))
            .map_or_else(String::new, |of| format!("@{}", fill::text(of)));
        let key = format!("{name}{}", if item.every.is_empty() { "" } else { &about });
        self.push(key, table, row, scope, parts, vec![])
    }

    fn push(
        &mut self,
        key: String,
        table: &str,
        row: Value,
        scope: Values,
        parts: &[String],
        children: Vec<String>,
    ) -> Result<(), SampleError> {
        let mut key = key.to_lowercase();
        let taken = |key: &str| self.entries.iter().any(|entry| entry.key == key);
        if taken(&key) {
            // Azure names a few resources after another one, such as the SQL
            // side of a virtual machine. The first keeps the short name.
            let azure_type = fill::text(&row["type"]);
            let kind = azure_type.rsplit('/').next().unwrap_or_default();
            key = format!("{kind}:{key}");
            if taken(&key) {
                return Err(wrong(&key, "two entries have this name"));
            }
        }
        let mut belongs = parts.to_vec();
        belongs.push(key.clone());
        for container in ["group", "subscription"] {
            if let Some(name) = scope.get(container) {
                belongs.push(format!("{container}:{}", fill::text(name).to_lowercase()));
            }
        }
        self.entries.push(Entry {
            id: fill::text(&row["id"]),
            key,
            table: table.to_owned(),
            row,
            children,
            scope,
            belongs,
        });
        Ok(())
    }
}
