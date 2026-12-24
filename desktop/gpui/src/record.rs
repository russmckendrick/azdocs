//! Shared inspector body. A finding index identifies an occurrence within this
//! immutable snapshot even if another check has the same title and resource.
use crate::{
    components::*,
    data::Estate,
    theme::{palette, words},
};
use azdocs::{
    labels::edge_label,
    model::{rows::cell_to_string, short_name},
};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use std::{rc::Rc, sync::Arc};

#[derive(Clone, Copy)]
pub(crate) enum Jump {
    Finding(usize),
    Resource(usize),
    /// Its place on the estate map.
    Map(usize),
    /// Only what it connects to.
    Network(usize),
    Changes(usize),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Evidence,
    Details,
    Connections,
}

/// A line of a panel that opens something.
pub(crate) fn row_button(id: impl Into<ElementId>, cx: &App) -> Button {
    row(id, false, cx).w_full().h_auto().px_2().py_1p5()
}

pub(crate) fn tabs(
    active: Tab,
    first: Option<&str>,
    cx: &App,
    change: impl Fn(Tab, &mut Window, &mut App) + 'static,
) -> Div {
    let w = &words(cx).gpui;
    let change = Rc::new(change);
    segments(cx).self_center().children(
        [
            (Tab::Evidence, first, "evidence-tab"),
            (Tab::Details, Some(w.review_details.as_str()), "details-tab"),
            (
                Tab::Connections,
                Some(w.connections.as_str()),
                "connections-tab",
            ),
        ]
        .into_iter()
        .filter_map(|(tab, title, id)| {
            let change = change.clone();
            Some(
                segment(id, active == tab, cx)
                    .label(title?.to_owned())
                    .on_click(move |_, win, cx| change(tab, win, cx)),
            )
        }),
    )
}

pub(crate) fn identity(e: &Estate, ix: usize, icon: &Arc<Image>, cx: &App) -> Div {
    let row = &e.rows[ix];
    let group = &e.groups[row.group];
    let sub = e
        .subscriptions
        .iter()
        .find(|s| s.id == group.subscription)
        .map_or(&group.subscription, |s| &s.name);
    let full = row.resource.name.clone();
    let picture = img(icon.clone())
        .size(px(48.))
        .flex_none()
        .object_fit(ObjectFit::Contain);
    v_flex()
        .w_full()
        .items_center()
        .gap_1()
        .child(
            div()
                .id("record-identity-name")
                .w_full()
                .tooltip(move |win, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(full.clone()).build(win, cx)
                })
                .child(masthead(picture, &row.resource.name, &row.kind, cx)),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette(cx).secondary)
                .child(format!("{sub}  /  {}", group.name)),
        )
}

/// Goes to the place of a resource on the map, from wherever it is named.
pub(crate) fn map_button(id: impl Into<ElementId>, name: &str, ink: Hsla, cx: &App) -> Button {
    let hint = &words(cx).gpui.show_map;
    Button::new(id)
        .ghost()
        .xsmall()
        .flex_none()
        .icon(Icon::new(IconName::Network).text_color(ink))
        .accessibility_label(format!("{hint} · {name}"))
        .tooltip(hint.clone())
}

/// The same as [`identity`] on one line, for a resource that is not the subject.
pub(crate) fn mention(e: &Estate, ix: usize, icon: &Arc<Image>, cx: &App) -> Div {
    let row = &e.rows[ix];
    let group = &e.groups[row.group];
    let sub = e
        .subscriptions
        .iter()
        .find(|s| s.id == group.subscription)
        .map_or(&group.subscription, |s| &s.name);
    let quiet = |text: String| {
        div()
            .truncate()
            .text_xs()
            .text_color(palette(cx).secondary)
            .child(text)
    };
    h_flex()
        .w_full()
        .gap_2p5()
        .child(
            img(icon.clone())
                .size(px(28.))
                .flex_none()
                .object_fit(ObjectFit::Contain),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .items_start()
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(row.resource.name.clone()),
                )
                .child(quiet(row.kind.clone()))
                .child(quiet(format!("{sub}  /  {}", group.name))),
        )
}

pub(crate) fn missing_tags(e: &Estate, row: &crate::data::Row) -> Vec<String> {
    let mut keys = Vec::new();
    for &i in &row.issues {
        let f = &e.findings[i];
        if f.query_name != "missing_required_tags" {
            continue;
        }
        if let Some(items) = f
            .detail
            .as_ref()
            .and_then(|v| v.get("missing"))
            .and_then(|v| v.as_array())
        {
            for item in items {
                if let Some(key) = item.as_str()
                    && !keys.iter().any(|k| k == key)
                {
                    keys.push(key.to_owned());
                }
            }
        }
    }
    keys
}

pub(crate) fn body(
    e: &Arc<Estate>,
    ix: usize,
    tab: Tab,
    cx: &App,
    jump: impl Fn(Jump, &mut Window, &mut App) + 'static,
) -> Div {
    let w = words(cx);
    let c = &w.common.columns;
    let d = &w.desktop.record;
    let p = palette(cx);
    let row = &e.rows[ix];
    let r = &row.resource;
    let jump = Rc::new(jump);
    let mut view = v_flex().gap_3p5();
    if tab == Tab::Connections {
        if row.links.is_empty() {
            return view.child(
                group(cx).child(
                    div()
                        .py_1p5()
                        .text_color(p.secondary)
                        .child(d.no_relationship_rows.clone()),
                ),
            );
        }
        let map = jump.clone();
        view = view.child(
            primary("explore-resource")
                .self_center()
                .icon(Icon::new(IconName::GitBranch).small())
                .label(w.gpui.estate_focus.clone())
                .on_click(move |_, win, cx| map(Jump::Network(ix), win, cx)),
        );
        for (outbound, heading) in [(true, &d.outbound), (false, &d.inbound)] {
            let group_links: Vec<_> = row
                .links
                .iter()
                .enumerate()
                .filter(|(_, l)| l.outbound == outbound)
                .collect();
            if group_links.is_empty() {
                continue;
            }
            let total = group_links.len();
            let mut items = vec![];
            for (i, link) in group_links {
                let name = short_name(&link.peer);
                let relation = edge_label(link.kind, w);
                if let Some(target) = e.row_index(&link.peer) {
                    let go = jump.clone();
                    let locate = jump.clone();
                    let target_kind = e.rows[target].kind.clone();
                    items.push(
                        row_button(("neighbour", i), cx)
                            .accessibility_label(format!("{name} · {relation}"))
                            .tooltip(link.peer.clone())
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_start()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .w_full()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(p.accent)
                                                    .truncate()
                                                    .child(name.to_owned()),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_xs()
                                                    .text_color(p.secondary)
                                                    .truncate()
                                                    .child(format!("{relation} · {target_kind}")),
                                            ),
                                    )
                                    .child(
                                        map_button(("neighbour-map", i), name, p.secondary, cx)
                                            .on_click(move |_, win, cx| {
                                                cx.stop_propagation();
                                                locate(Jump::Map(target), win, cx)
                                            }),
                                    ),
                            )
                            .on_click(move |_, win, cx| go(Jump::Resource(target), win, cx))
                            .into_any_element(),
                    );
                } else {
                    items.push(
                        v_flex()
                            .w_full()
                            .px_2()
                            .py_1()
                            .gap_0p5()
                            .child(
                                div()
                                    .w_full()
                                    .text_color(p.text)
                                    .truncate()
                                    .child(name.to_owned()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_xs()
                                    .text_color(p.secondary)
                                    .truncate()
                                    .child(relation.to_owned()),
                            )
                            .into_any_element(),
                    );
                }
            }
            view = view.child(titled(
                heading,
                Some(total),
                group(cx).px_1().child(rows(items, (8., 8.), cx)),
                cx,
            ));
        }
        return view;
    }

    // 1. Compact metadata (Location + ARM ID) — avoids repeating identity() fields.
    let id = r.display_id.clone();
    let portal = azure_portal_url(&e.snapshot().tenant, &id);
    let mono = cx.theme().mono_font_family.clone();
    let hint = w.gpui.copy.clone();
    let portal_label = w.gpui.open_in_portal.clone();
    let arm = h_flex()
        .w_full()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .id("record-arm-id")
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family(mono)
                .text_xs()
                .text_color(p.secondary)
                .tooltip({
                    let full = id.clone();
                    move |win, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(full.clone()).build(win, cx)
                    }
                })
                .child(id.clone()),
        )
        .child(
            Button::new("copy-id")
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Copy))
                .accessibility_label(d.copy_id.clone())
                .tooltip(format!("{hint} · {}", d.copy_id))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(id.clone()))
                }),
        )
        .when_some(portal, |bar, url| {
            bar.child(
                Button::new("open-portal")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::ExternalLink))
                    .accessibility_label(portal_label.clone())
                    .tooltip(format!("{portal_label} · {url}"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            )
        });
    view = view.child(
        group(cx).child(rows(
            [
                div()
                    .py_2()
                    .child(pair(&c.location, &row.location, cx))
                    .into_any_element(),
                arm.py_1p5().into_any_element(),
            ],
            (0., 0.),
            cx,
        )),
    );

    // 2. Audit findings (promoted near top with semantic severity dots & colours).
    let mut items = vec![];
    for &i in &row.issues {
        let f = &e.findings[i];
        let sev_label = &w.common.severity.get(f.severity.as_str()).label;
        let go = jump.clone();
        items.push(
            row_button(("record-finding", i), cx)
                .accessibility_label(format!("{sev_label} · {}", f.title))
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .pt_1()
                                .child(dot(severity_color(f.severity.as_str(), cx))),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .items_start()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(severity_ink(f.severity.as_str(), cx))
                                        .child(sev_label.clone()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .whitespace_normal()
                                        .text_color(p.text)
                                        .child(f.title.clone()),
                                ),
                        ),
                )
                .on_click(move |_, win, cx| go(Jump::Finding(i), win, cx))
                .into_any_element(),
        );
    }
    let findings = if items.is_empty() {
        group(cx).child(
            div()
                .py_1p5()
                .text_color(p.secondary)
                .child(d.no_findings.clone()),
        )
    } else {
        group(cx).px_1().child(rows(items, (24., 8.), cx))
    };
    view = view.child(titled(
        &d.findings_title,
        (!row.issues.is_empty()).then_some(row.issues.len()),
        findings,
        cx,
    ));

    // 3. Tags + any missing required tags from recorded audit findings.
    let missing = missing_tags(e, row);
    let present_tags = r
        .tags
        .as_ref()
        .and_then(|v| v.as_object())
        .filter(|map| !map.is_empty());
    if !missing.is_empty() || present_tags.is_some() {
        let gaps = (!missing.is_empty()).then(|| {
            h_flex()
                .py_2()
                .flex_wrap()
                .gap_1()
                .children(
                    missing
                        .into_iter()
                        .map(|key| chip(format!("Missing: {key}"), p.danger_text)),
                )
                .into_any_element()
        });
        let tags = present_tags.into_iter().flatten().map(|(k, v)| {
            div()
                .py_2()
                .child(pair(k, cell_to_string(Some(v)), cx))
                .into_any_element()
        });
        view = view.child(titled(
            &c.tags,
            present_tags.map(|map| map.len()),
            group(cx).child(rows(gaps.into_iter().chain(tags), (0., 0.), cx)),
            cx,
        ));
    }

    // 4. Collapsible monospace JSON blocks for raw ARM bags.
    let ptr = Arc::as_ptr(e) as usize;
    for (label, bag) in [
        (&d.properties, &r.properties),
        (&d.sku, &r.sku),
        (&d.identity, &r.identity),
    ] {
        if let Some(value) = bag {
            let pretty = serde_json::to_string_pretty(value).unwrap_or_default();
            view = view.child(code_disclosure(
                SharedString::from(format!("rec-{ptr}-{ix}-{label}")),
                label.clone(),
                pretty,
            ));
        }
    }

    // 5. Lazy, collapsed-by-default collected query detail.
    view.child(crate::queries::collected(e.clone(), ix))
}

/// Build an Azure Portal deep link for any ARM resource, resource group, or
/// subscription ID: `https://portal.azure.com/#@<tenant>/resource<arm_id>`.
pub(crate) fn azure_portal_url(tenant_id: &str, arm_id: &str) -> Option<String> {
    let arm_id = arm_id.trim();
    const PREFIX: &str = "/subscriptions/";
    if arm_id.len() <= PREFIX.len() || !arm_id[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        return None;
    }
    let mut encoded = String::with_capacity(arm_id.len());
    for ch in arm_id.chars() {
        match ch {
            '%' => encoded.push_str("%25"),
            ' ' => encoded.push_str("%20"),
            '#' => encoded.push_str("%23"),
            '?' => encoded.push_str("%3F"),
            '&' => encoded.push_str("%26"),
            '+' => encoded.push_str("%2B"),
            _ => encoded.push(ch),
        }
    }
    let tenant = tenant_id.trim();
    if !tenant.is_empty()
        && !tenant
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '#' | '?'))
    {
        Some(format!(
            "https://portal.azure.com/#@{tenant}/resource{encoded}"
        ))
    } else {
        Some(format!("https://portal.azure.com/#resource{encoded}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn unit_azure_portal_url_formats_resources_groups_and_subscriptions() {
        let tenant = "72f988bf-86f1-41af-91ab-2d7cd011db47";
        let vm = "/subscriptions/sub-1/resourceGroups/rg-app/providers/Microsoft.Compute/virtualMachines/vm 01";
        assert_eq!(
            azure_portal_url(tenant, vm).as_deref(),
            Some(
                "https://portal.azure.com/#@72f988bf-86f1-41af-91ab-2d7cd011db47/resource/subscriptions/sub-1/resourceGroups/rg-app/providers/Microsoft.Compute/virtualMachines/vm%2001"
            )
        );
        assert_eq!(
            azure_portal_url("", "/subscriptions/sub-1/resourceGroups/rg-app").as_deref(),
            Some("https://portal.azure.com/#resource/subscriptions/sub-1/resourceGroups/rg-app")
        );
        assert_eq!(azure_portal_url(tenant, "not-an-arm-id"), None);
        assert_eq!(azure_portal_url(tenant, "/subscriptions/"), None);
    }
}
