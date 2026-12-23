//! Collapsing subnet endpoints onto the virtual networks that own them.

use std::collections::HashSet;

use crate::model::Edge;
use serde_json::Value;

/// Subnets are not rows in `resources` (ARG's resources table does not return
/// them), so edges that end on a subnet id would dangle and the desktop would
/// drop them. Collapse those endpoints onto the owning VNet — which is a row —
/// keeping the subnet name in the edge properties, and dedupe what collapsing
/// merges together. Self-loops (subnet→its own VNet) disappear entirely.
pub fn resolve_subnet_endpoints(edges: Vec<Edge>, known_ids: &HashSet<String>) -> Vec<Edge> {
    let mut resolved = Vec::new();
    let mut seen = HashSet::new();
    for mut edge in edges {
        let mut notes = Vec::new();
        for (endpoint, role) in [
            (&mut edge.source_id, "sourceSubnet"),
            (&mut edge.target_id, "targetSubnet"),
        ] {
            if !known_ids.contains(endpoint.as_str())
                && let Some((vnet_id, subnet_name)) = split_subnet_id(endpoint)
            {
                notes.push((role, subnet_name));
                *endpoint = vnet_id;
            }
        }
        if edge.source_id == edge.target_id {
            continue;
        }
        if !notes.is_empty() {
            let props = edge
                .properties
                .get_or_insert_with(|| Value::Object(serde_json::Map::new()));
            if let Some(map) = props.as_object_mut() {
                for (role, subnet_name) in notes {
                    map.insert(role.to_owned(), Value::String(subnet_name));
                }
            }
        }
        if seen.insert((edge.source_id.clone(), edge.target_id.clone(), edge.kind)) {
            resolved.push(edge);
        }
    }
    resolved
}

/// `…/virtualnetworks/<vnet>/subnets/<name>` → the VNet id and subnet name.
/// Ids are already normalized to lowercase by the model layer.
fn split_subnet_id(id: &str) -> Option<(String, String)> {
    let (vnet_id, subnet_name) = id.split_once("/subnets/")?;
    if !vnet_id.contains("/virtualnetworks/") || subnet_name.is_empty() {
        return None;
    }
    Some((vnet_id.to_owned(), subnet_name.to_owned()))
}
