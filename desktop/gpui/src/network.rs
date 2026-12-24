//! Writes a database as plain resources, links and regions, with an icon for each kind
//! of resource. The website draws and moves these by itself.
use crate::data::{Estate, Source};
use anyhow::Context as _;
use azdocs::{
    diagram::icons,
    labels::Labels,
    model::{EdgeKind, azure_types, azure_values::region_catalogue},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Serialize)]
struct Network<'a> {
    regions: Vec<Place<'a>>,
    /// The pairs of regions, by name, whose networks are peered.
    peered: BTreeSet<(&'a str, &'a str)>,
    resources: Vec<Member<'a>>,
    /// The two ends, as places in `resources`, and how the first relates to the second.
    links: BTreeSet<(usize, usize, &'a str)>,
}

#[derive(Serialize)]
struct Place<'a> {
    name: &'a str,
    latitude: f64,
    longitude: f64,
    resources: usize,
}

#[derive(Serialize)]
struct Member<'a> {
    name: &'a str,
    kind: &'a str,
    icon: String,
    group: Option<&'a str>,
    region: &'a str,
    findings: usize,
}

/// Writes the newest snapshot to `network.json` in `out`, and the icons to `icons/`.
pub(crate) fn write(database: &Path, out: &Path) -> anyhow::Result<()> {
    let labels = Labels::builtin()?;
    let source = Source {
        path: Some(database.to_owned()),
        snapshot: None,
    };
    let estate = Estate::load(source, &labels)?;
    let folder = out.join("icons");
    std::fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;

    let ends = links(&estate);
    let used: BTreeSet<_> = ends.iter().flat_map(|&(a, b, _)| [a, b]).collect();
    let place: BTreeMap<_, _> = used.iter().enumerate().map(|(at, &ix)| (ix, at)).collect();
    let words = &labels.desktop.topology.edge_kinds;
    let network = Network {
        regions: regions(&estate),
        peered: peered(&estate),
        resources: members(&estate, &used, &folder)?,
        links: ends
            .iter()
            .map(|(a, b, kind)| (place[a], place[b], words[*kind].as_str()))
            .collect(),
    };
    save(
        &out.join("network.json"),
        serde_json::to_string(&network)?.as_bytes(),
    )
}

fn save(path: &Path, contents: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, contents).with_context(|| path.display().to_string())
}

/// The regions in use, busiest first.
fn regions(e: &Estate) -> Vec<Place<'static>> {
    let mut counts = BTreeMap::<String, usize>::new();
    for location in e.rows.iter().filter_map(|r| r.resource.location.as_ref()) {
        *counts.entry(location.to_ascii_lowercase()).or_default() += 1;
    }
    let mut places: Vec<_> = region_catalogue()
        .iter()
        .filter_map(|(key, region)| {
            Some(Place {
                name: &region.display_name,
                latitude: region.latitude,
                longitude: region.longitude,
                resources: *counts.get(key)?,
            })
        })
        .collect();
    places.sort_by_key(|p| (std::cmp::Reverse(p.resources), p.name));
    places
}

fn peered(e: &Estate) -> BTreeSet<(&str, &str)> {
    e.rows
        .iter()
        .flat_map(|row| row.links.iter().map(move |link| (row, link)))
        .filter(|(_, link)| link.kind == EdgeKind::PeeredWith)
        .filter_map(|(row, link)| {
            let peer = &e.rows[e.row_index(&link.peer)?];
            Some((row.location.as_str(), peer.location.as_str()))
        })
        .filter(|(a, b)| a < b)
        .collect()
}

/// Every link between two resources, as their rows. A network card or a disk stands
/// inside the resource it belongs to, as it does on the app's maps.
fn links(e: &Estate) -> BTreeSet<(usize, usize, &'static str)> {
    let host = |ix: usize| {
        let row = &e.rows[ix];
        if !azure_types::folds_into_host(&row.resource.azure_type) {
            return ix;
        }
        row.links
            .iter()
            .filter(|l| l.outbound && l.kind == EdgeKind::AttachedTo)
            .filter_map(|l| e.row_index(&l.peer))
            .find(|&to| azure_types::is_attachment_host(&e.rows[to].resource.azure_type))
            .unwrap_or(ix)
    };
    let mut ends = BTreeSet::new();
    for (ix, row) in e.rows.iter().enumerate() {
        for link in row.links.iter().filter(|l| l.outbound) {
            if let Some(peer) = e.row_index(&link.peer) {
                let (from, to) = (host(ix), host(peer));
                if from != to {
                    ends.insert((from, to, link.kind.as_str()));
                }
            }
        }
    }
    ends
}

fn members<'a>(
    e: &'a Estate,
    used: &BTreeSet<usize>,
    folder: &Path,
) -> anyhow::Result<Vec<Member<'a>>> {
    let mut drawn = BTreeSet::new();
    let mut members = vec![];
    for &ix in used {
        let row = &e.rows[ix];
        let icon = row.resource.azure_type.replace(['.', '/'], "-");
        if drawn.insert(icon.clone()) {
            save(
                &folder.join(format!("{icon}.svg")),
                &icons::svg_bytes(&row.resource.azure_type),
            )?;
        }
        members.push(Member {
            name: &row.resource.name,
            kind: &row.kind,
            icon,
            group: e.groups.get(row.group).map(|g| g.name.as_str()),
            region: &row.location,
            findings: row.issues.len(),
        });
    }
    Ok(members)
}

#[cfg(test)]
mod tests {
    use super::write;

    #[test]
    fn unit_network_joins_an_endpoint_to_its_database_when_cards_are_folded() {
        let sample = crate::sample_estate::open().unwrap();
        let out = tempfile::tempdir().unwrap();
        write(&sample.database, out.path()).unwrap();
        let text = std::fs::read_to_string(out.path().join("network.json")).unwrap();
        let network: serde_json::Value = serde_json::from_str(&text).unwrap();
        let resources = network["resources"].as_array().unwrap();
        let place = |name: &str| resources.iter().position(|r| r["name"] == name).unwrap();
        let ends = [place("pe-sql") as u64, place("sql-prod") as u64];
        assert!(network["links"].as_array().unwrap().iter().any(|link| {
            ends.contains(&link[0].as_u64().unwrap()) && ends.contains(&link[1].as_u64().unwrap())
        }));
        assert!(!network["regions"].as_array().unwrap().is_empty());
        assert!(resources.iter().all(|r| {
            let icon = format!("icons/{}.svg", r["icon"].as_str().unwrap());
            out.path().join(icon).is_file()
        }));
    }
}
