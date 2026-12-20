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
        Icon, Sizable,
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
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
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

fn attribute(name: &str, value: &str, cx: &App) -> Div {
    let copy = value.to_owned();
    let hint = &words(cx).gpui.copy;
    h_flex()
        .gap_1()
        .child(pair(name, value, cx).flex_1().min_w_0())
        .child(
            Button::new(SharedString::from(format!("copy-{name}")))
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Copy).small())
                .accessibility_label(format!("{hint} · {name}"))
                .tooltip(hint.clone())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                }),
        )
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
    let group = &e.groups[row.group];
    let sub = e
        .subscriptions
        .iter()
        .find(|s| s.id == group.subscription)
        .map_or(&group.subscription, |s| &s.name);
    let jump = Rc::new(jump);
    let mut view = v_flex().gap_3();
    if tab == Tab::Connections {
        if row.links.is_empty() {
            return view.child(d.no_relationship_rows.clone());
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
        for (i, link) in row.links.iter().enumerate() {
            let direction = if link.outbound {
                &d.outbound
            } else {
                &d.inbound
            };
            let name = short_name(&link.peer);
            let title = format!("{direction} · {}", edge_label(link.kind, w));
            let mut item = v_flex().gap_1().child(caption(&title, cx));
            if let Some(target) = e.row_index(&link.peer) {
                let go = jump.clone();
                item = item.child(
                    Button::new(("neighbour", i))
                        .ghost()
                        .small()
                        .w_full()
                        .accessibility_label(name.to_owned())
                        .tooltip(link.peer.clone())
                        .child(
                            div()
                                .w_full()
                                .text_color(p.accent)
                                .truncate()
                                .child(name.to_owned()),
                        )
                        .on_click(move |_, win, cx| go(Jump::Resource(target), win, cx)),
                );
            } else {
                item = item.child(name.to_owned());
            }
            view = view.child(item);
        }
        return view;
    }
    let id = r.display_id.clone();
    view = view
        .child(attribute(&c.r#type, &row.kind, cx))
        .child(attribute(&c.location, &row.location, cx))
        .child(attribute(&c.subscription, sub, cx))
        .child(attribute(&c.resource_group, &group.name, cx))
        .child(
            Button::new("copy-id")
                .outline()
                .small()
                .self_start()
                .label(d.copy_id.clone())
                .icon(Icon::new(IconName::Copy))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(id.clone()))
                }),
        );
    if let Some(tags) = r
        .tags
        .as_ref()
        .and_then(|v| v.as_object())
        .filter(|map| !map.is_empty())
    {
        view = view.child(caption(&c.tags, cx)).children(
            tags.iter()
                .map(|(k, v)| pair(k, cell_to_string(Some(v)), cx)),
        );
    }
    view = view
        .child(caption(&d.findings_title, cx))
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
        let title = format!(
            "{} · {}",
            w.common.severity.get(f.severity.as_str()).label,
            f.title
        );
        let go = jump.clone();
        view = view.child(
            Button::new(("record-finding", i))
                .ghost()
                .h_auto()
                .py_1()
                .w_full()
                .accessibility_label(title.clone())
                .child(
                    div()
                        .text_sm()
                        .w_full()
                        .whitespace_normal()
                        .text_color(p.accent)
                        .child(title),
                )
                .on_click(move |_, win, cx| go(Jump::Finding(i), win, cx)),
        );
    }
    for (label, bag) in [
        (&d.properties, &r.properties),
        (&d.sku, &r.sku),
        (&d.identity, &r.identity),
    ] {
        if let Some(value) = bag {
            view = view.child(field(
                label,
                &serde_json::to_string_pretty(value).unwrap_or_default(),
                cx,
            ));
        }
    }
    view.child(crate::queries::collected(e.clone(), ix))
}
