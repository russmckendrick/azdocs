//! Reading network shape out of a VNet resource's `properties` blob.
//!
//! ARG returns a VNet's subnets inline rather than as separate rows, so both the
//! print diagrams (`diagram/graph.rs`) and the desktop topology builder have to
//! dig the same fields out of the same untyped JSON. They had two independent
//! copies of that knowledge — same paths, same fallbacks, character for
//! character in places — differing only in the nodes they built afterwards.
//! This module owns the parsing; callers keep their own node types.

use serde_json::Value;

use super::Resource;

/// A subnet as declared inside its VNet's `properties.subnets`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubnetInfo {
    /// Lowercased ARM id — the join key, per the project-wide rule.
    pub id: String,
    /// `name` from the payload, else the last segment of the id with its
    /// original casing preserved for display.
    pub name: String,
    /// The first CIDR, for a label with room for one.
    pub address_prefix: Option<String>,
    /// Every CIDR: `properties.addressPrefix`, or the newer
    /// `properties.addressPrefixes`, which Azure writes in its place.
    pub address_prefixes: Vec<String>,
    /// How many network interfaces and endpoints it records in it.
    pub in_use: usize,
    /// The original id of the security group on it.
    pub security_group: Option<String>,
}

/// An address range, as its first and last address. IPv4 and IPv6 ranges never
/// overlap each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AddressRange {
    v6: bool,
    first: u128,
    last: u128,
}

impl AddressRange {
    /// Parse `10.0.0.0/16`. Host bits are dropped, as Azure does.
    pub fn parse(cidr: &str) -> Option<Self> {
        let (address, bits) = cidr.trim().split_once('/')?;
        let bits: u32 = bits.parse().ok()?;
        let (v6, address, width) = match address.parse::<std::net::IpAddr>().ok()? {
            std::net::IpAddr::V4(ip) => (false, u128::from(u32::from(ip)), 32),
            std::net::IpAddr::V6(ip) => (true, u128::from(ip), 128),
        };
        let host = width - u32::min(bits, width);
        if bits > width {
            return None;
        }
        let mask = if host == 128 {
            u128::MAX
        } else {
            (1_u128 << host) - 1
        };
        let first = address & !mask;
        Some(Self {
            v6,
            first,
            last: first | mask,
        })
    }

    pub fn is_v4(&self) -> bool {
        !self.v6
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.v6 == other.v6 && self.first <= other.last && other.first <= self.last
    }

    /// How many addresses, as a float: enough for a share of a whole.
    pub fn size(&self) -> f64 {
        (self.last - self.first) as f64 + 1.0
    }

    /// Where `inner` starts within this range and how much of it that takes,
    /// both from 0 to 1. `None` when it lies elsewhere.
    pub fn share(&self, inner: &Self) -> Option<(f64, f64)> {
        (self.v6 == inner.v6 && inner.first >= self.first && inner.last <= self.last).then(|| {
            (
                (inner.first - self.first) as f64 / self.size(),
                inner.size() / self.size(),
            )
        })
    }
}

/// Address prefixes declared on a VNet, in payload order.
///
/// Empty when the resource is not a VNet, carries no `properties`, or the shape
/// is not what ARG normally returns — callers decide whether to join them for a
/// label or take the first.
pub fn vnet_address_prefixes(vnet: &Resource) -> Vec<String> {
    vnet.properties
        .as_ref()
        .and_then(|p| p.get("addressSpace"))
        .and_then(|space| space.get("addressPrefixes"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// How much of a network's IPv4 space its subnets take, from 0 to 1. `None`
/// when it records no range that can be read.
pub fn vnet_address_use(vnet: &Resource) -> Option<f64> {
    let space: Vec<_> = vnet_address_prefixes(vnet)
        .iter()
        .filter_map(|prefix| AddressRange::parse(prefix))
        .filter(AddressRange::is_v4)
        .collect();
    let total: f64 = space.iter().map(AddressRange::size).sum();
    let subnets = vnet_subnets(vnet);
    let taken: f64 = subnets
        .iter()
        .flat_map(|subnet| &subnet.address_prefixes)
        .filter_map(|prefix| AddressRange::parse(prefix))
        .filter(|subnet| space.iter().any(|range| range.share(subnet).is_some()))
        .map(|subnet| subnet.size())
        .sum();
    (total > 0.0).then_some(taken / total)
}

/// Subnets declared inline on a VNet, in payload order.
///
/// Entries without an `id` are skipped: the id is the join key every caller
/// needs, and a subnet without one cannot be connected to anything.
pub fn vnet_subnets(vnet: &Resource) -> Vec<SubnetInfo> {
    let Some(subnets) = vnet
        .properties
        .as_ref()
        .and_then(|p| p.get("subnets"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    subnets
        .iter()
        .filter_map(|subnet| {
            let raw_id = subnet.get("id").and_then(Value::as_str)?;
            let name = subnet
                .get("name")
                .and_then(Value::as_str)
                // From the original id, not the lowercased one: a fallback name
                // is still display text, and display keeps its casing.
                .unwrap_or_else(|| super::short_name(raw_id))
                .to_owned();
            let mut address_prefixes: Vec<String> = subnet
                .pointer("/properties/addressPrefixes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            if let Some(single) = subnet
                .pointer("/properties/addressPrefix")
                .and_then(Value::as_str)
                && !address_prefixes.iter().any(|prefix| prefix == single)
            {
                address_prefixes.insert(0, single.to_owned());
            }
            Some(SubnetInfo {
                id: raw_id.to_lowercase(),
                name,
                address_prefix: address_prefixes.first().cloned(),
                address_prefixes,
                in_use: subnet
                    .pointer("/properties/ipConfigurations")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len),
                security_group: subnet
                    .pointer("/properties/networkSecurityGroup/id")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        })
        .collect()
}

/// One end's view of a peering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeeringInfo {
    /// The original id of the network at the other end.
    pub remote: String,
    pub state: Option<String>,
    pub forwarded_traffic: Option<bool>,
    pub remote_gateway: Option<bool>,
}

/// Peerings declared on a VNet, by the network they lead to.
pub fn vnet_peerings(vnet: &Resource) -> Vec<PeeringInfo> {
    let mut peerings: Vec<_> = items(vnet, "virtualNetworkPeerings")
        .filter_map(|peering| {
            let flag = |name: &str| peering.get(name).and_then(Value::as_bool);
            Some(PeeringInfo {
                remote: peering
                    .pointer("/remoteVirtualNetwork/id")
                    .and_then(Value::as_str)?
                    .to_owned(),
                state: peering
                    .get("peeringState")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                forwarded_traffic: flag("allowForwardedTraffic"),
                remote_gateway: flag("useRemoteGateways"),
            })
        })
        .collect();
    peerings.sort_by_key(|peering| peering.remote.to_lowercase());
    peerings
}

/// A rule someone added to a security group. Azure's defaults are not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleInfo {
    pub name: String,
    pub priority: Option<u64>,
    pub inbound: Option<bool>,
    pub allow: Option<bool>,
    /// `None` for any protocol.
    pub protocol: Option<String>,
    /// Each empty for anywhere, or any port.
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub ports: Vec<String>,
}

/// The rules declared on a security group, inbound first, then by priority.
pub fn security_rules(group: &Resource) -> Vec<RuleInfo> {
    let Some(rules) = group
        .properties
        .as_ref()
        .and_then(|p| p.get("securityRules"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut rules: Vec<_> = rules
        .iter()
        .filter_map(|rule| {
            let properties = rule.get("properties")?;
            let word = |name: &str| properties.get(name).and_then(Value::as_str);
            // Azure writes one value under the singular name and several
            // under the plural, and may write both.
            let several = |one: &str, many: &str| {
                let mut values: Vec<String> = properties
                    .get(many)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .chain(word(one))
                    .filter(|value| !value.is_empty() && *value != "*")
                    .map(str::to_owned)
                    .collect();
                values.sort();
                values.dedup();
                values
            };
            let is = |name: &str, wanted: &str| word(name).map(|w| w.eq_ignore_ascii_case(wanted));
            // A rule can name application groups in place of addresses.
            let named = |field: &str| -> Vec<String> {
                properties
                    .get(field)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|group| group.get("id").and_then(Value::as_str))
                    .map(|id| super::short_name(id).to_owned())
                    .collect()
            };
            let mut from = several("sourceAddressPrefix", "sourceAddressPrefixes");
            from.extend(named("sourceApplicationSecurityGroups"));
            let mut to = several("destinationAddressPrefix", "destinationAddressPrefixes");
            to.extend(named("destinationApplicationSecurityGroups"));
            Some(RuleInfo {
                name: rule.get("name").and_then(Value::as_str)?.to_owned(),
                priority: properties.get("priority").and_then(Value::as_u64),
                inbound: is("direction", "inbound"),
                allow: is("access", "allow"),
                protocol: word("protocol")
                    .filter(|protocol| *protocol != "*")
                    .map(str::to_uppercase),
                from,
                to,
                ports: several("destinationPortRange", "destinationPortRanges"),
            })
        })
        .collect();
    rules.sort_by(|a, b| {
        (a.inbound != Some(true), a.priority, &a.name).cmp(&(
            b.inbound != Some(true),
            b.priority,
            &b.name,
        ))
    });
    rules
}

fn items<'a>(resource: &'a Resource, list: &str) -> impl Iterator<Item = &'a Value> {
    resource
        .properties
        .as_ref()
        .and_then(|p| p.get(list))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("properties"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vnet(properties: Value) -> Resource {
        Resource {
            id: "/subscriptions/s/resourcegroups/rg/providers/microsoft.network/virtualnetworks/v"
                .to_owned(),
            display_id:
                "/subscriptions/S/resourceGroups/rg/providers/Microsoft.Network/virtualNetworks/v"
                    .to_owned(),
            name: "v".to_owned(),
            azure_type: "microsoft.network/virtualnetworks".to_owned(),
            kind: None,
            location: None,
            resource_group: Some("rg".to_owned()),
            subscription_id: "s".to_owned(),
            tags: None,
            sku: None,
            identity: None,
            properties: Some(properties),
        }
    }

    #[test]
    fn unit_reads_every_address_prefix_when_the_vnet_declares_several() {
        let resource = vnet(json!({
            "addressSpace": { "addressPrefixes": ["10.0.0.0/16", "10.1.0.0/16"] }
        }));
        assert_eq!(
            vnet_address_prefixes(&resource),
            vec!["10.0.0.0/16".to_owned(), "10.1.0.0/16".to_owned()]
        );
    }

    #[test]
    fn unit_returns_no_prefixes_when_properties_are_missing_or_misshapen() {
        let mut resource = vnet(json!({}));
        assert!(vnet_address_prefixes(&resource).is_empty());
        resource.properties = None;
        assert!(vnet_address_prefixes(&resource).is_empty());
        resource.properties = Some(json!({ "addressSpace": { "addressPrefixes": "10.0.0.0/16" } }));
        assert!(vnet_address_prefixes(&resource).is_empty());
    }

    #[test]
    fn unit_lowercases_the_subnet_id_when_arg_returns_mixed_casing() {
        let resource = vnet(json!({
            "subnets": [{
                "id": "/subscriptions/S/resourceGroups/RG/providers/Microsoft.Network/virtualNetworks/V/subnets/App",
                "name": "app",
                "properties": { "addressPrefix": "10.0.1.0/24" }
            }]
        }));
        let subnets = vnet_subnets(&resource);
        assert_eq!(subnets.len(), 1);
        assert_eq!(
            subnets[0].id,
            "/subscriptions/s/resourcegroups/rg/providers/microsoft.network/virtualnetworks/v/subnets/app"
        );
        assert_eq!(subnets[0].address_prefix.as_deref(), Some("10.0.1.0/24"));
    }

    #[test]
    fn unit_falls_back_to_the_id_segment_with_original_casing_when_name_is_absent() {
        let resource = vnet(json!({
            "subnets": [{ "id": "/subscriptions/s/.../subnets/AppTier" }]
        }));
        let subnets = vnet_subnets(&resource);
        assert_eq!(subnets[0].name, "AppTier", "display text keeps its casing");
        assert!(subnets[0].address_prefix.is_none());
    }

    #[test]
    fn unit_reads_a_subnet_range_when_only_the_plural_property_is_present() {
        let resource = vnet(json!({
            "subnets": [{
                "id": "/a/subnets/data",
                "properties": { "addressPrefixes": ["10.0.2.0/24", "fd00::/64"] }
            }]
        }));

        let subnets = vnet_subnets(&resource);

        assert_eq!(subnets[0].address_prefix.as_deref(), Some("10.0.2.0/24"));
        assert_eq!(subnets[0].address_prefixes.len(), 2);
    }

    #[test]
    fn unit_address_ranges_overlap_only_within_one_family() {
        let wide = AddressRange::parse("10.0.0.0/16").unwrap();
        let inside = AddressRange::parse("10.0.4.0/22").unwrap();
        let beside = AddressRange::parse("10.1.0.0/16").unwrap();
        let six = AddressRange::parse("::/0").unwrap();

        assert!(wide.overlaps(&inside) && inside.overlaps(&wide));
        assert!(!wide.overlaps(&beside));
        assert!(!wide.overlaps(&six), "IPv6 is a separate space");
        assert_eq!(wide.share(&inside), Some((4.0 / 256.0, 4.0 / 256.0)));
        assert_eq!(beside.share(&inside), None);
    }

    #[test]
    fn unit_address_range_rejects_what_is_not_a_cidr() {
        for text in ["", "10.0.0.0", "10.0.0.0/33", "VirtualNetwork/8", "::/129"] {
            assert!(AddressRange::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn unit_skips_subnets_without_an_id_when_parsing() {
        let resource = vnet(json!({
            "subnets": [{ "name": "orphan" }, { "id": "/a/subnets/kept" }]
        }));
        let subnets = vnet_subnets(&resource);
        assert_eq!(subnets.len(), 1);
        assert_eq!(subnets[0].name, "kept");
    }

    #[test]
    fn unit_returns_no_subnets_when_the_vnet_declares_none() {
        assert!(vnet_subnets(&vnet(json!({}))).is_empty());
    }

    #[test]
    fn unit_address_use_counts_only_subnets_inside_the_space() {
        let half = vnet(json!({
            "addressSpace": {"addressPrefixes": ["10.0.0.0/24", "fd00::/64"]},
            "subnets": [
                {"id": "/v/subnets/a", "properties": {"addressPrefix": "10.0.0.0/25"}},
                {"id": "/v/subnets/b", "properties": {"addressPrefix": "10.9.0.0/25"}},
            ],
        }));

        assert_eq!(vnet_address_use(&half), Some(0.5));
        assert_eq!(vnet_address_use(&vnet(json!({}))), None);
    }

    #[test]
    fn unit_reads_what_a_subnet_holds_and_what_guards_it() {
        let subnets = vnet_subnets(&vnet(json!({"subnets": [{
            "id": "/V/subnets/A",
            "name": "a",
            "properties": {
                "ipConfigurations": [{"id": "x"}, {"id": "y"}],
                "networkSecurityGroup": {"id": "/G/Nsg"}
            }
        }]})));

        assert_eq!(subnets[0].in_use, 2);
        assert_eq!(subnets[0].security_group.as_deref(), Some("/G/Nsg"));
    }

    #[test]
    fn unit_reads_peerings_in_the_order_of_their_networks() {
        let peerings = vnet_peerings(&vnet(json!({"virtualNetworkPeerings": [
            {"properties": {"remoteVirtualNetwork": {"id": "/V/b"}, "peeringState": "Connected"}},
            {"properties": {"remoteVirtualNetwork": {"id": "/V/A"}, "useRemoteGateways": true}},
            {"properties": {"peeringState": "Connected"}}
        ]})));

        assert_eq!(peerings.len(), 2);
        assert_eq!(peerings[0].remote, "/V/A");
        assert_eq!(peerings[0].remote_gateway, Some(true));
        assert_eq!(peerings[1].state.as_deref(), Some("Connected"));
    }

    #[test]
    fn unit_reads_security_rules_inbound_first_with_any_left_empty() {
        let rules = security_rules(&vnet(json!({"securityRules": [
            {"name": "out", "properties": {"direction": "Outbound", "priority": 1, "access": "Deny"}},
            {"name": "in", "properties": {
                "direction": "Inbound", "priority": 200, "access": "Allow", "protocol": "Tcp",
                "sourceAddressPrefix": "*", "destinationAddressPrefixes": ["10.0.0.2", "10.0.0.1"],
                "destinationPortRange": "22", "destinationPortRanges": ["443", "22"]
            }}
        ]})));

        assert_eq!(rules[0].name, "in");
        assert_eq!(rules[0].allow, Some(true));
        assert_eq!(rules[0].protocol.as_deref(), Some("TCP"));
        assert!(rules[0].from.is_empty());
        assert_eq!(rules[0].to, ["10.0.0.1", "10.0.0.2"]);
        assert_eq!(rules[0].ports, ["22", "443"]);
        assert_eq!(rules[1].allow, Some(false));
    }
}
