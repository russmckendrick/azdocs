//! The Contoso sample: an estate described in two data files and rendered into
//! an ordinary azdocs database.
//!
//! Nothing downstream knows it is a sample. The rows go through the same query
//! pack, ingest and post-pass as a real collection, so every report, map and
//! finding comes out of the code a real estate would use.

mod config;
mod expand;
mod fill;
pub mod kql;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use chrono::{DateTime, NaiveDate, NaiveTime, SecondsFormat, TimeDelta, Utc};
use include_dir::{Dir, include_dir};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::collect::{self, ingest, websites};
use crate::config::AuditConfig;
use crate::error::SampleError;
use crate::model::diff::flatten;
use crate::model::websites::{CapturedWebsite, EndpointStatus, WebsiteEndpoint, WebsiteEvidence};
use crate::model::{QueryRun, Snapshot, SnapshotStatus, normalize_arm_id};
use crate::querypack::{QueryKind, QueryPack};
use crate::store::Store;
use config::{EstateFile, How, ServicesFile, SnapshotEntry};
use expand::Entry;
use kql::{Row, Tables};

const CONTOSO: &str = include_str!("../../data/sample/contoso.toml");
const SERVICES: &str = include_str!("../../data/sample/services.toml");

/// A picture of each of Contoso's websites, named after its host. They are of
/// pages served from a developer's machine: nobody ever visits the addresses.
static PICTURES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/data/sample/websites/pictures");

/// Half past seven: collections run before anyone is at work.
const TAKEN_AT: NaiveTime = match NaiveTime::from_hms_opt(7, 30, 0) {
    Some(time) => time,
    None => NaiveTime::MIN,
};

/// When a collection on this day ran.
pub fn collected_on(day: NaiveDate) -> DateTime<Utc> {
    day.and_time(TAKEN_AT).and_utc()
}

/// When the last one before `now` ran.
pub fn last_collected(now: DateTime<Utc>) -> DateTime<Utc> {
    let today = collected_on(now.date_naive());
    if today > now {
        today - TimeDelta::days(1)
    } else {
        today
    }
}

/// An estate read, checked and spread out into rows, ready to be dated.
pub struct Sample {
    estate: EstateFile,
    services: ServicesFile,
    entries: Vec<Entry>,
    /// Which rows each snapshot has: the first, and the first without.
    lives: Vec<(usize, usize)>,
}

impl Sample {
    /// The Contoso estate azdocs ships with.
    pub fn builtin() -> Result<Self, SampleError> {
        Self::parse(CONTOSO, "contoso.toml")
    }

    pub fn from_file(path: &Path) -> Result<Self, SampleError> {
        let file = path.display().to_string();
        let source = std::fs::read_to_string(path).map_err(|source| SampleError::Read {
            file: file.clone(),
            source,
        })?;
        Self::parse(&source, &file)
    }

    /// Read an estate against the services azdocs knows.
    pub fn parse(source: &str, file: &str) -> Result<Self, SampleError> {
        let estate: EstateFile = config::parse(source, file)?;
        let services: ServicesFile = config::parse(SERVICES, "services.toml")?;
        let entries = expand::entries(&estate, &services)?;
        let lives = lives(&estate.snapshots, &entries)?;
        Ok(Self {
            estate,
            services,
            entries,
            lives,
        })
    }

    pub fn company(&self) -> &str {
        &self.estate.estate.company
    }

    pub fn tenant_id(&self) -> &str {
        &self.estate.estate.tenant_id
    }

    pub fn required_tags(&self) -> &[String] {
        &self.estate.estate.required_tags
    }

    /// Names that do not begin as the Cloud Adoption Framework says, each with
    /// its type. What Azure names itself is left out.
    pub fn misnamed(&self) -> Vec<(String, String)> {
        let mut wrong = Vec::new();
        for entry in &self.entries {
            let (name, azure_type) = (
                fill::text(&entry.row["name"]),
                fill::text(&entry.row["type"]),
            );
            // Azure makes this group, and what is in it, for a cluster.
            if fill::text(&entry.row["resourceGroup"]).starts_with("MC_") {
                continue;
            }
            let group = ["rg".to_owned()];
            let prefixes = match azure_type.as_str() {
                "microsoft.resources/subscriptions/resourcegroups" => group.as_slice(),
                _ if entry.table == "resources" => self
                    .services
                    .types
                    .iter()
                    .find(|(known, _)| known.eq_ignore_ascii_case(&azure_type))
                    .map_or(&[][..], |(_, service)| service.prefix.as_slice()),
                _ => &[],
            };
            // Some services, such as storage, allow no hyphens in a name.
            let begins = |prefix: &String| {
                name.strip_prefix(prefix.as_str())
                    .is_some_and(|rest| rest.starts_with('-') || !name.contains('-'))
            };
            if !prefixes.is_empty() && !prefixes.iter().any(begins) {
                wrong.push((name, azure_type));
            }
        }
        wrong
    }

    /// Render every snapshot into a new database at `path`, which must not
    /// exist. `newest` dates the last one; the others count back from it.
    pub fn write(&self, path: &Path, newest: DateTime<Utc>) -> Result<(), SampleError> {
        let store = Store::open_in_memory()?;
        self.render(&store, newest)?;
        store.save_as(path)?;
        Ok(())
    }

    /// Render every snapshot into `store`, oldest first; returns their ids.
    pub fn render(&self, store: &Store, newest: DateTime<Utc>) -> Result<Vec<String>, SampleError> {
        let pack = QueryPack::builtin()?;
        let mut ids = Vec::new();
        let mut before: Option<Vec<Row>> = None;
        for (index, entry) in self.estate.snapshots.iter().enumerate() {
            let taken = newest - TimeDelta::days(i64::from(entry.days_ago));
            let mut tables = self.tables(index, newest, taken)?;
            let resources = tables.get("resources").cloned().unwrap_or_default();
            if let Some(before) = before.replace(resources.clone()) {
                tables.insert(
                    "resourcechanges".to_owned(),
                    self.changes(&before, &resources, taken),
                );
            }
            ids.push(self.collect(store, &pack, entry, &tables, taken)?);
        }
        Ok(ids)
    }

    /// Resource Graph's tables as they stood at one snapshot.
    fn tables(
        &self,
        index: usize,
        newest: DateTime<Utc>,
        taken: DateTime<Utc>,
    ) -> Result<BTreeMap<String, Vec<Row>>, SampleError> {
        let ids: HashMap<&str, &str> = self
            .entries
            .iter()
            .map(|entry| (entry.key.as_str(), entry.id.as_str()))
            .collect();
        let mut rows: Vec<(&str, Value)> = Vec::new();
        for (entry, (from, until)) in self.entries.iter().zip(&self.lives) {
            if index < *from || index >= *until {
                continue;
            }
            let mut row = entry.row.clone();
            // The newest patch first: each describes the time before it, so an
            // older one has the last word about an older snapshot.
            for later in self.estate.snapshots[index + 1..].iter().rev() {
                for was in later.was.iter().filter(|was| entry.patched_by(was)) {
                    let fields = Value::Object(was.fields.clone());
                    fill::lay_over(&mut row, &fill::values(&fields, &entry.scope, &entry.key)?);
                }
            }
            let mut answer = |what: &str, about: &str| {
                let unknown = |problem: String| SampleError::Entry {
                    entry: entry.key.clone(),
                    problem,
                };
                let day = |from: DateTime<Utc>| {
                    let days: f64 = about
                        .parse()
                        .map_err(|_| unknown(format!("`{about}` is not a number of days")))?;
                    let at = from + TimeDelta::seconds((days * 86_400.0) as i64);
                    Ok(at.to_rfc3339_opts(SecondsFormat::Secs, true))
                };
                match what {
                    "id" | "group" | "subscription" => {
                        let key = match what {
                            "id" => about.to_lowercase(),
                            other => format!("{other}:{}", about.to_lowercase()),
                        };
                        ids.get(key.as_str())
                            .map(|id| (*id).to_owned())
                            .ok_or_else(|| unknown(format!("there is no {what} `{about}`")))
                    }
                    "uuid" => Ok(uuid(about)),
                    "hash" => Ok(hex::encode(&Sha256::digest(about.as_bytes())[..4])),
                    // Azure keeps the first four addresses of every subnet.
                    "octet" => Ok((4 + number(about) % 240).to_string()),
                    "lower" => Ok(about.to_lowercase()),
                    "date" => day(newest),
                    "taken" => day(taken),
                    other => Err(unknown(format!("there is no `{{{other}:...}}`"))),
                }
            };
            let mut row = fill::functions(&row, &mut answer)?;
            name_children(&mut row, &entry.children);
            rows.push((&entry.table, row));
        }
        self.link(&mut rows);

        let mut tables = BTreeMap::<String, Vec<Row>>::new();
        for (table, row) in rows {
            if let Value::Object(row) = row {
                tables.entry(table.to_owned()).or_default().push(row);
            }
        }
        for rows in tables.values_mut() {
            rows.sort_by_key(|row| fill::text(row.get("id").unwrap_or(&Value::Null)));
        }
        Ok(tables)
    }

    /// Write what Azure repeats on the far end of a reference, so a network
    /// security group lists its subnets without the estate saying so twice.
    fn link(&self, rows: &mut [(&str, Value)]) {
        let mut writes = Vec::new();
        for (_, row) in rows.iter() {
            let own = fill::text(&row["id"]);
            for link in &self.services.links {
                if row["type"] != link.from.to_lowercase() {
                    continue;
                }
                let path: Vec<_> = link.path.split('.').collect();
                let mut found = Vec::new();
                references(row, &path, &own, &mut found);
                writes.extend(
                    found
                        .into_iter()
                        .map(|(from, to)| (link, own.clone(), from, to)),
                );
            }
        }
        let at: HashMap<String, usize> = rows
            .iter()
            .enumerate()
            .map(|(at, (_, row))| (normalize_arm_id(&fill::text(&row["id"])), at))
            .collect();
        for (link, resource, from, to) in writes {
            let Some(row) = at.get(&normalize_arm_id(&to)).map(|at| &mut rows[*at].1) else {
                continue;
            };
            let name = |id: &str| id.rsplit('/').next().unwrap_or_default().to_owned();
            let scope = Map::from_iter(
                [
                    ("from_name", name(&resource)),
                    ("from_resource", resource),
                    ("to_name", name(&to)),
                    ("from", from),
                    ("to", to),
                ]
                .map(|(key, value)| (key.to_owned(), Value::String(value))),
            );
            // Ids never hold a placeholder, so this cannot fail on its scope;
            // a wrong name in `services.toml` is caught by the sample's tests.
            let Ok(value) = fill::values(&link.value, &scope, "links") else {
                continue;
            };
            let slot = place(row, &link.to);
            match link.how {
                How::Set => *slot = value,
                How::Count => *slot = Value::from(slot.as_i64().unwrap_or(0) + 1),
                How::Add => match slot {
                    Value::Array(items) => items.push(value),
                    other => *other = Value::Array(vec![value]),
                },
            }
        }
    }

    /// Azure's own change log, from the difference between two snapshots.
    fn changes(&self, before: &[Row], after: &[Row], taken: DateTime<Utc>) -> Vec<Row> {
        let by_id = |rows: &[Row]| -> BTreeMap<String, Row> {
            rows.iter()
                .map(|row| {
                    (
                        fill::text(row.get("id").unwrap_or(&Value::Null)),
                        row.clone(),
                    )
                })
                .collect()
        };
        let (before, after) = (by_id(before), by_id(after));
        let mut ids: Vec<_> = before.keys().chain(after.keys()).collect();
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| {
                let (old, new) = (before.get(id), after.get(id));
                let kind = match (old, new) {
                    (None, _) => "Create",
                    (_, None) => "Delete",
                    (old, new) if old == new => return None,
                    _ => "Update",
                };
                let mut fields = Map::new();
                if let (Some(old), Some(new)) = (old, new) {
                    let (old, new) = (
                        flatten(&Value::Object(old.clone())),
                        flatten(&Value::Object(new.clone())),
                    );
                    let mut paths: Vec<_> = old.keys().chain(new.keys()).collect();
                    paths.sort();
                    paths.dedup();
                    for path in paths
                        .into_iter()
                        .filter(|path| old.get(*path) != new.get(*path))
                    {
                        fields.insert(
                            path.clone(),
                            json!({"previousValue": old.get(path), "newValue": new.get(path)}),
                        );
                    }
                }
                // Azure keeps this log for fourteen days.
                let at = taken - TimeDelta::minutes(i64::from(number(id) % (13 * 24 * 60)));
                let seed = format!("change:{id}:{taken}");
                let row = new.or(old)?;
                let Value::Object(change) = json!({
                    "id": format!("{id}/providers/Microsoft.Resources/changes/{}", uuid(&seed)),
                    "name": uuid(&seed),
                    "type": "microsoft.resources/changes",
                    "subscriptionId": row.get("subscriptionId"),
                    "resourceGroup": row.get("resourceGroup"),
                    "properties": {
                        "targetResourceId": id,
                        "targetResourceType": row.get("type"),
                        "changeType": kind,
                        "changeAttributes": {
                            "timestamp": at.to_rfc3339_opts(SecondsFormat::Secs, true),
                            "changedBy": self.estate.values.get("changed_by"),
                            "changedByType": "Application",
                            "clientType": "Azure DevOps",
                            "correlationId": uuid(&format!("{seed}:run")),
                        },
                        "changes": fields,
                    },
                }) else {
                    return None;
                };
                Some(change)
            })
            .collect()
    }

    /// Run the query pack over one snapshot's tables, as a collection would.
    fn collect(
        &self,
        store: &Store,
        pack: &QueryPack,
        entry: &SnapshotEntry,
        tables: &BTreeMap<String, Vec<Row>>,
        taken: DateTime<Utc>,
    ) -> Result<String, SampleError> {
        let estate = &self.estate.estate;
        let snapshot = Snapshot {
            id: uuid(&format!("snapshot:{}:{}", estate.tenant_id, entry.key)),
            created_at: taken,
            tenant_id: estate.tenant_id.clone(),
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            status: SnapshotStatus::Running,
            notes: Some(entry.notes.clone()),
            heartbeat_at: None,
            interrupted_at: None,
        };
        store.insert_snapshot(&snapshot)?;
        if let Some(name) = entry.failed.keys().find(|name| pack.get(name).is_none()) {
            return Err(SampleError::Entry {
                entry: entry.key.clone(),
                problem: format!("there is no query `{name}` to fail"),
            });
        }
        let subscriptions: Vec<String> = tables
            .get("resourcecontainers")
            .into_iter()
            .flatten()
            .filter(|row| {
                row.get("type") == Some(&Value::from("microsoft.resources/subscriptions"))
            })
            .map(|row| fill::text(row.get("subscriptionId").unwrap_or(&Value::Null)))
            .collect();
        let engine = Tables {
            rows: tables,
            now: taken,
        };
        let mut outcome = collect::Outcome::default();
        for def in pack.all() {
            let error = entry.failed.get(&def.name).cloned();
            let mut run = QueryRun {
                query_name: def.name.clone(),
                category: def.category.clone(),
                row_count: None,
                duration_ms: Some(180 + u64::from(number(&format!("{}{taken}", def.name)) % 900)),
                error,
                rows_dropped: None,
                provenance: Some(def.provenance(&subscriptions)),
            };
            outcome.total += 1;
            if run.error.is_some() {
                outcome.failed += 1;
                outcome.inventory_incomplete |= def.kind == QueryKind::Inventory;
            } else {
                let rows = kql::run(&def.kql, &engine).map_err(|source| SampleError::Query {
                    query: def.name.clone(),
                    source,
                })?;
                let kept = ingest::ingest(store, &snapshot.id, def, &rows)?;
                run.row_count = Some(rows.len() as u64);
                run.rows_dropped = Some(kept.rows_dropped);
            }
            store.record_query_run(&snapshot.id, &run)?;
        }
        let audit = AuditConfig {
            required_tags: estate.required_tags.clone(),
            ..AuditConfig::default()
        };
        collect::settle(store, &snapshot.id, &audit, &outcome)?;

        let evidence = website_evidence(tables, taken);
        let endpoints = websites::discover(&store.resources(&snapshot.id)?, &evidence);
        store.save_website_inventory(&snapshot.id, &endpoints, &evidence)?;
        for (url, capture) in pictures(&endpoints, taken) {
            store.save_website_capture(&snapshot.id, &url, &capture)?;
        }
        Ok(snapshot.id)
    }
}

/// What the app would have photographed after collecting: one picture for each
/// address, a few seconds apart. A host azdocs has no picture of has none.
fn pictures(
    endpoints: &[WebsiteEndpoint],
    taken: DateTime<Utc>,
) -> BTreeMap<String, CapturedWebsite> {
    let mut captures = BTreeMap::new();
    let ready = endpoints
        .iter()
        .filter(|endpoint| endpoint.status == EndpointStatus::Ready);
    for endpoint in ready {
        let (Some(host), Some(url)) = (&endpoint.hostname, &endpoint.url) else {
            continue;
        };
        let Some(picture) = PICTURES.get_file(format!("{host}.png")) else {
            continue;
        };
        let after = TimeDelta::seconds(90 + 4 * captures.len() as i64);
        captures
            .entry(url.clone())
            .or_insert_with(|| CapturedWebsite {
                final_url: url.clone(),
                captured_at: (taken + after).to_rfc3339(),
                renderer: "WebKit".to_owned(),
                png: picture.contents().to_vec(),
            });
    }
    captures
}

/// What a collection asks Front Door for besides Resource Graph: one answer
/// for each resource and kind, with the rows it returned.
fn website_evidence(
    tables: &BTreeMap<String, Vec<Row>>,
    taken: DateTime<Utc>,
) -> Vec<WebsiteEvidence> {
    let mut answers = BTreeMap::<(String, String), Vec<Value>>::new();
    for row in tables.get("website_evidence").into_iter().flatten() {
        let text = |key: &str| fill::text(row.get(key).unwrap_or(&Value::Null));
        // `.../profiles/name/customDomains/name` is about the profile.
        let about = text("id").rsplitn(3, '/').last().map(normalize_arm_id);
        answers
            .entry((about.unwrap_or_default(), text("kind")))
            .or_default()
            .push(Value::Object(row.clone()));
    }
    answers
        .into_iter()
        .map(|((resource_id, kind), rows)| WebsiteEvidence {
            resource_id,
            kind,
            collected_at: taken.to_rfc3339(),
            rows,
            error: None,
        })
        .collect()
}

/// When each entry appears and goes. A pattern that matches nothing is a typo.
fn lives(
    snapshots: &[SnapshotEntry],
    entries: &[Entry],
) -> Result<Vec<(usize, usize)>, SampleError> {
    let mut lives = vec![(0, usize::MAX); entries.len()];
    for (index, snapshot) in snapshots.iter().enumerate() {
        let nothing = |pattern: &str| SampleError::Entry {
            entry: snapshot.key.clone(),
            problem: format!("`{pattern}` matches nothing in the estate"),
        };
        for (pattern, adds) in snapshot
            .adds
            .iter()
            .map(|pattern| (pattern, true))
            .chain(snapshot.removes.iter().map(|pattern| (pattern, false)))
        {
            let mut found = false;
            for (entry, life) in entries.iter().zip(&mut lives) {
                if entry.belongs_to(pattern) {
                    found = true;
                    if adds {
                        life.0 = life.0.max(index);
                    } else {
                        life.1 = life.1.min(index);
                    }
                }
            }
            if !found {
                return Err(nothing(pattern));
            }
        }
        for was in &snapshot.was {
            for pattern in &was.matches {
                let one = config::Was {
                    matches: vec![pattern.clone()],
                    ..was.clone()
                };
                if !entries.iter().any(|entry| entry.patched_by(&one)) {
                    return Err(nothing(pattern));
                }
            }
        }
    }
    Ok(lives)
}

/// Give every named member of these lists the id Azure would: the resource's
/// own, the list's name, then the member's.
fn name_children(row: &mut Value, children: &[String]) {
    let own = fill::text(&row["id"]);
    for list in children {
        let Some(Value::Array(members)) = row
            .get_mut("properties")
            .and_then(|properties| properties.get_mut(list))
        else {
            continue;
        };
        for member in members.iter_mut().filter_map(Value::as_object_mut) {
            if let Some(name) = member.get("name").map(fill::text)
                && !member.contains_key("id")
            {
                member.insert("id".to_owned(), format!("{own}/{list}/{name}").into());
            }
        }
    }
}

/// Every id at `path`, with the id of whatever holds it: the nearest list
/// member that has one, else the resource.
fn references(value: &Value, path: &[&str], holder: &str, found: &mut Vec<(String, String)>) {
    let Some((step, rest)) = path.split_first() else {
        if let Some(id) = value.as_str().filter(|id| !id.is_empty()) {
            found.push((holder.to_owned(), id.to_owned()));
        }
        return;
    };
    if *step == "*" {
        for member in value.as_array().into_iter().flatten() {
            let holder = member
                .get("id")
                .and_then(Value::as_str)
                .filter(|_| *rest != ["id"])
                .unwrap_or(holder);
            references(member, rest, holder, found);
        }
    } else if let Some(next) = value.get(*step) {
        references(next, rest, holder, found);
    }
}

/// The value at a dotted path, made on the way there if it is missing.
fn place<'a>(value: &'a mut Value, path: &str) -> &'a mut Value {
    path.split('.').fold(value, |value, step| {
        if !value.is_object() {
            *value = Value::Object(Map::new());
        }
        // `Value` indexing by string inserts null into an object.
        &mut value[step]
    })
}

/// A number that never changes for the same words.
fn number(seed: &str) -> u32 {
    let hash = Sha256::digest(seed.as_bytes());
    u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]])
}

/// An id that never changes for the same words.
pub(crate) fn uuid(seed: &str) -> String {
    let hash = Sha256::digest(seed.as_bytes());
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash[..16]);
    uuid::Builder::from_random_bytes(bytes)
        .into_uuid()
        .to_string()
}
