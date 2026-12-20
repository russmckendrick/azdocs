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

pub(crate) fn tabs(
    active: Tab,
    first: Option<&str>,
    cx: &App,
    change: impl Fn(Tab, &mut Window, &mut App) + 'static,
) -> Div {
    let w = &words(cx).gpui;
    let change = Rc::new(change);
    h_flex().gap_1().flex_wrap().children(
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
                choice(id, active == tab, cx)
                    .small()
                    .toggled(active == tab)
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
    v_flex()
        .gap_2()
        .w_full()
        .child(
            h_flex().w_full().gap_2().child(art(icon)).child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .id("record-identity-name")
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .tooltip({
                                let full = row.resource.name.clone();
                                move |win, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(full.clone())
                                        .build(win, cx)
                                }
                            })
                            .child(row.resource.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette(cx).secondary)
                            .truncate()
                            .child(row.kind.clone()),
                    ),
            ),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette(cx).secondary)
                .child(format!("{sub}  /  {}", group.name)),
        )
}

fn missing_tags(e: &Estate, row: &crate::data::Row) -> Vec<String> {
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
    let mut view = v_flex().gap_3();
    if tab == Tab::Connections {
        if row.links.is_empty() {
            return view.child(
                div()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(d.no_relationship_rows.clone()),
            );
        }
        let map = jump.clone();
        view = view.child(
            primary("explore-resource")
                .small()
                .self_start()
                .icon(Icon::new(IconName::GitBranch))
                .label(w.gpui.show_map.clone())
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
            let mut section_box = v_flex().gap_1p5().child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(caption(heading, cx))
                    .child(count(group_links.len(), cx)),
            );
            for (i, link) in group_links {
                let name = short_name(&link.peer);
                let relation = edge_label(link.kind, w);
                if let Some(target) = e.row_index(&link.peer) {
                    let go = jump.clone();
                    let target_kind = e.rows[target].kind.clone();
                    section_box = section_box.child(
                        Button::new(("neighbour", i))
                            .ghost()
                            .h_auto()
                            .py_1()
                            .w_full()
                            .accessibility_label(format!("{name} · {relation}"))
                            .tooltip(link.peer.clone())
                            .child(
                                v_flex()
                                    .w_full()
                                    .items_start()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .w_full()
                                            .text_xs()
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
                            .on_click(move |_, win, cx| go(Jump::Resource(target), win, cx)),
                    );
                } else {
                    section_box = section_box.child(
                        v_flex()
                            .w_full()
                            .px_2()
                            .py_1()
                            .gap_0p5()
                            .child(
                                div()
                                    .w_full()
                                    .text_xs()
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
                            ),
                    );
                }
            }
            view = view.child(section_box);
        }
        return view;
    }

    // 1. Compact metadata (Location + ARM ID) — avoids repeating identity() fields.
    let id = r.display_id.clone();
    let mono = cx.theme().mono_font_family.clone();
    let hint = w.gpui.copy.clone();
    view = view.child(pair(&c.location, &row.location, cx)).child(
        h_flex()
            .w_full()
            .items_center()
            .gap_1p5()
            .rounded_md()
            .bg(p.track)
            .px_2()
            .py_1()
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
            ),
    );

    // 2. Audit findings (promoted near top with semantic severity dots & colours).
    view = view
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(caption(&d.findings_title, cx))
                .when(!row.issues.is_empty(), |v| {
                    v.child(count(row.issues.len(), cx))
                }),
        )
        .when(row.issues.is_empty(), |v| {
            v.child(
                div()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(d.no_findings.clone()),
            )
        });
    for &i in &row.issues {
        let f = &e.findings[i];
        let sev_label = &w.common.severity.get(f.severity.as_str()).label;
        let sev_color = severity_color(f.severity.as_str(), cx);
        let go = jump.clone();
        view = view.child(
            Button::new(("record-finding", i))
                .ghost()
                .h_auto()
                .py_1()
                .w_full()
                .accessibility_label(format!("{sev_label} · {}", f.title))
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_2()
                        .child(div().pt_1().child(dot(sev_color)))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .items_start()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(sev_color)
                                        .child(sev_label.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .w_full()
                                        .whitespace_normal()
                                        .text_color(p.text)
                                        .child(f.title.clone()),
                                ),
                        ),
                )
                .on_click(move |_, win, cx| go(Jump::Finding(i), win, cx)),
        );
    }

    // 3. Tags + any missing required tags from recorded audit findings.
    let missing = missing_tags(e, row);
    let present_tags = r
        .tags
        .as_ref()
        .and_then(|v| v.as_object())
        .filter(|map| !map.is_empty());
    if !missing.is_empty() || present_tags.is_some() {
        view = view.child(
            h_flex()
                .justify_between()
                .items_center()
                .child(caption(&c.tags, cx))
                .when_some(present_tags, |v, map| v.child(count(map.len(), cx))),
        );
        if !missing.is_empty() {
            view = view.child(
                h_flex().flex_wrap().gap_1().children(
                    missing
                        .into_iter()
                        .map(|key| chip(format!("Missing: {key}"), p.danger)),
                ),
            );
        }
        if let Some(tags) = present_tags {
            view = view.children(
                tags.iter()
                    .map(|(k, v)| pair(k, cell_to_string(Some(v)), cx)),
            );
        }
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
