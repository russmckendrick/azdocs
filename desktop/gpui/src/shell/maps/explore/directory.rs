use super::*;

#[derive(PartialEq)]
struct DirectoryKey {
    revision: u64,
    query: SharedString,
    connections: bool,
    resources: bool,
    pending: bool,
    active: Option<usize>,
    class: Option<String>,
}

enum Entry {
    Groups(usize),
    Subscription(usize),
    Resources(usize),
    Group { index: usize, expanded: bool },
    Resource(usize),
    Empty,
    Members(usize),
    Member(usize, usize),
    Connections,
    Link(usize, String),
    NoLinks,
}

pub(super) struct Directory {
    groups: Vec<(usize, usize)>,
    key: Option<DirectoryKey>,
    items: Vec<Entry>,
    pub(super) list: ListState,
    pub(super) restore: Option<ListOffset>,
}

impl Directory {
    pub(super) fn new(estate: &Estate) -> Self {
        let mut groups = estate
            .subscriptions
            .iter()
            .enumerate()
            .flat_map(|(sub, branch)| branch.groups.iter().map(move |&ix| (ix, sub)))
            .collect::<Vec<_>>();
        groups.sort_by_key(|&(ix, sub)| {
            let g = &estate.groups[ix];
            (
                &estate.subscriptions[sub].name,
                &g.subscription,
                &g.name,
                &g.id,
            )
        });
        Self {
            groups,
            key: None,
            items: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(64.)),
            restore: None,
        }
    }

    fn groups(
        &mut self,
        estate: &Estate,
        subscriptions: &[String],
        lanes: &[String],
        open: &std::collections::BTreeSet<usize>,
        needle: &str,
    ) {
        let mut count = 0;
        let mut previous = None;
        self.items.push(Entry::Groups(0));
        for &(index, subscription) in &self.groups {
            let g = &estate.groups[index];
            if !subscriptions.is_empty() && !subscriptions.contains(&g.subscription) {
                continue;
            }
            if needle.is_empty() && !lanes.contains(&g.subscription) {
                if previous != Some(subscription) {
                    self.items.push(Entry::Subscription(subscription));
                    previous = Some(subscription);
                }
                count += 1;
                continue;
            }
            let expanded = open.contains(&index) || !needle.is_empty();
            let matches = needle.is_empty()
                || g.subscription.contains(needle)
                || g.name.to_lowercase().contains(needle)
                || estate.subscriptions[subscription]
                    .name
                    .to_lowercase()
                    .contains(needle);
            let start = self.items.len();
            self.items.push(Entry::Group { index, expanded });
            if expanded {
                self.items.extend(
                    g.members
                        .iter()
                        .filter(|&&ix| matches || estate.rows[ix].search.contains(needle))
                        .map(|&ix| Entry::Resource(ix)),
                );
            }
            if !matches && self.items.len() == start + 1 {
                self.items.pop();
                continue;
            }
            count += 1;
            if previous != Some(subscription) {
                self.items.insert(start, Entry::Subscription(subscription));
                previous = Some(subscription);
            }
        }
        self.items[0] = Entry::Groups(count);
        if self.items.len() == 1 {
            self.items.push(Entry::Empty);
        }
    }

    fn links(
        &mut self,
        estate: &Estate,
        graph: &TopologyGraphDto,
        active: Option<usize>,
        needle: &str,
        class: Option<&str>,
    ) {
        if let Some(ix) = active {
            self.items.push(Entry::Members(ix));
            if !graph.nodes[ix].group_ids.is_empty() {
                let ids = graph.nodes[ix]
                    .group_ids
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>();
                self.items.extend(
                    self.groups
                        .iter()
                        .filter(|(i, _)| ids.contains(&estate.groups[*i].id))
                        .map(|&(index, _)| Entry::Group {
                            index,
                            expanded: false,
                        }),
                );
            }
            self.items
                .extend((0..graph.nodes[ix].member_ids.len()).map(|j| Entry::Member(ix, j)));
        }
        self.items.push(Entry::Connections);
        let names = graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n.name.as_str()))
            .collect::<BTreeMap<_, _>>();
        for (ix, link) in graph.links.iter().enumerate() {
            if let Some(family) = class
                && link.kind_class != family
            {
                continue;
            }
            let a = names
                .get(link.source_id.as_str())
                .copied()
                .unwrap_or_default();
            let z = names
                .get(link.target_id.as_str())
                .copied()
                .unwrap_or_default();
            let title = format!("{a} → {z}");
            if needle.is_empty()
                || format!("{title} {}", link.label)
                    .to_lowercase()
                    .contains(needle)
            {
                self.items.push(Entry::Link(ix, title));
            }
        }
        if matches!(self.items.last(), Some(Entry::Connections)) {
            self.items.push(Entry::NoLinks);
        }
    }
}

fn disclosure(expanded: bool) -> Icon {
    Icon::new(if expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    })
    .small()
}

impl Maps {
    fn select_scope(&mut self, scope: explorer::Scope, win: &mut Window, cx: &mut Context<Self>) {
        self.linked.scope = scope;
        self.linked.row = None;
        self.active = None;
        self.connection = None;
        self.sidebar_changed(win, cx);
        cx.notify();
    }

    pub(in crate::shell::maps) fn invalidate_directory(&mut self) {
        self.browser.directory.key = None;
    }
    pub(in crate::shell::maps) fn reveal_row(&self, ix: usize) {
        let d = &self.browser.directory;
        if let Some(pos) = d
            .items
            .iter()
            .position(|item| matches!(item,Entry::Resource(i) if *i==ix))
        {
            d.list.scroll_to_reveal_item(pos);
        }
    }
    pub(super) fn prepare_directory(&mut self, cx: &App) {
        let connections = self.browser.connections;
        // A build changes revision before its scene arrives. The connection
        // indices must be regenerated again when the pending scene lands.
        let query = self.browser.query.read(cx).value();
        let key = DirectoryKey {
            revision: self.revision,
            connections,
            resources: self.linked.filtered.is_some()
                || matches!(self.request.mode, TopologyMode::Neighbourhood { .. }),
            query,
            pending: connections && self.pending.is_some(),
            active: if connections { self.active } else { None },
            class: if connections {
                self.browser.class.clone()
            } else {
                None
            },
        };
        if self.browser.directory.key.as_ref() == Some(&key)
            && (key.pending || self.browser.directory.restore.is_none())
        {
            return;
        }
        let selected = self.group_index();
        let lanes = self.expanded_lanes().to_vec();
        let directory = &mut self.browser.directory;
        let needle = key.query.trim().to_lowercase();
        let reset = directory.key.as_ref().is_none_or(|prev| {
            prev.query != key.query
                || prev.connections != key.connections
                || prev.resources != key.resources
        });
        let offset = directory.list.logical_scroll_top();

        directory.items.clear();
        if connections {
            if let Some(scene) = &self.scene {
                directory.links(
                    &self.estate,
                    &scene.graph,
                    self.active,
                    &needle,
                    self.browser.class.as_deref(),
                );
            }
        } else if key.resources {
            let estate = &self.estate;
            let scope = &self.request.scope.subscriptions;
            let mut rows = if let Some(filtered) = &self.linked.filtered {
                filtered.as_ref().clone()
            } else if let Some(group) = selected {
                estate.groups[group].members.clone()
            } else {
                (0..estate.rows.len())
                    .filter(|&i| {
                        scope.is_empty()
                            || scope.contains(&estate.groups[estate.rows[i].group].subscription)
                    })
                    .collect()
            };
            rows.retain(|&i| estate.rows[i].search.contains(&needle));
            if self.linked.filtered.is_none() {
                rows.sort_by_key(|&i| (&estate.rows[i].resource.name, &estate.rows[i].resource.id));
            }
            directory.items.push(Entry::Resources(rows.len()));
            if rows.is_empty() {
                directory.items.push(Entry::Empty)
            }
            directory
                .items
                .extend(rows.into_iter().map(Entry::Resource));
        } else {
            directory.groups(
                &self.estate,
                &self.request.scope.subscriptions,
                &lanes,
                &self.linked.open,
                &needle,
            );
        }
        directory.list.reset(directory.items.len());
        if !key.pending
            && let Some(restore) = directory.restore.take()
        {
            directory.list.scroll_to(restore);
            directory.key = Some(key);
            return;
        }
        if !reset {
            directory.list.scroll_to(offset);
        }
        if !connections
            && let Some(group) = selected
            && self.linked.row.is_none()
            && let Some(pos) = directory
                .items
                .iter()
                .position(|e| matches!(e,Entry::Group{index,..} if *index==group))
        {
            directory.list.scroll_to_reveal_item(pos);
        }
        directory.key = Some(key);
        if reset && let Some(ix) = self.linked.row {
            self.reveal_row(ix)
        }
    }

    pub(super) fn directory_item(&self, pos: usize, cx: &Context<Self>) -> AnyElement {
        let d = &words(cx).desktop;
        let t = &d.topology;
        let p = palette(cx);
        let e = &self.estate;
        let b = &self.browser;
        let mut item = v_flex().w_full().pb_0p5();
        match &b.directory.items[pos] {
            Entry::Resources(total) => {
                let title = if self.linked.filtered.is_some() {
                    &words(cx).gpui.estate_filtered
                } else if let Some(i) = self.group_index() {
                    &e.groups[i].name
                } else {
                    &d.overview.resources
                };
                item = item.child(
                    h_flex()
                        .px_2()
                        .pt_2()
                        .pb_1()
                        .justify_between()
                        .child(caption(title, cx))
                        .when(self.linked.filtered.is_some(), |v| {
                            v.child(
                                Button::new("clear-linked-filter")
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip(words(cx).gpui.estate_tree.clone())
                                    .on_click(cx.listener(|s, _, win, cx| {
                                        s.explorer
                                            .update(cx, |e, cx| e.clear_linked_filters(win, cx));
                                        s.linked.filtered = None;
                                        cx.notify()
                                    })),
                            )
                        })
                        .child(count(*total, cx)),
                );
            }
            Entry::Groups(total) => {
                item = item.child(
                    h_flex()
                        .px_2()
                        .pt_2()
                        .pb_1()
                        .justify_between()
                        .child(caption(&d.overview.resource_groups, cx))
                        .child(count(*total, cx)),
                )
            }
            &Entry::Subscription(ix) => {
                let sub = &e.subscriptions[ix];
                let expanded = self.expanded_lanes().contains(&sub.id);
                let scope = explorer::Scope::Subscription(ix);
                let here = self.linked.row.is_none() && self.linked.scope == scope;
                item = item.child(
                    h_flex()
                        .child(
                            Button::new(("toggle-subscription", ix))
                                .ghost()
                                .small()
                                .icon(disclosure(expanded))
                                .accessibility_label(sub.name.clone())
                                .on_click(cx.listener(move |s, _, win, cx| {
                                    let id = s.estate.subscriptions[ix].id.clone();
                                    s.toggle_lane(&id, cx);
                                    s.sidebar_changed(win, cx);
                                })),
                        )
                        .child(
                            row(("map-subscription", ix), here, cx)
                                .flex_1()
                                .min_w_0()
                                .h_8()
                                .px_2()
                                .accessibility_label(sub.name.clone())
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .child(art(&b.subscription))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(sub.name.clone()),
                                        )
                                        .child(tally(sub.groups.len(), here, cx)),
                                )
                                .on_click(cx.listener(move |s, _, win, cx| {
                                    if !expanded {
                                        let id = s.estate.subscriptions[ix].id.clone();
                                        s.toggle_lane(&id, cx);
                                    }
                                    s.select_scope(scope, win, cx);
                                })),
                        ),
                );
            }
            &Entry::Group {
                index: ix,
                expanded,
            } => {
                let g = &e.groups[ix];
                let scope = explorer::Scope::Group(ix);
                let here = self.linked.row.is_none() && self.group_index() == Some(ix);
                item = item.pl_4().child(
                    h_flex()
                        .child(
                            Button::new(("toggle-group", ix))
                                .ghost()
                                .small()
                                .icon(disclosure(expanded))
                                .accessibility_label(g.name.clone())
                                .on_click(cx.listener(move |s, _, win, cx| {
                                    s.toggle_group(ix, cx);
                                    s.sidebar_changed(win, cx);
                                })),
                        )
                        .child(
                            row(("map-group", ix), here, cx)
                                .flex_1()
                                .min_w_0()
                                .h_8()
                                .px_2()
                                .accessibility_label(g.name.clone())
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .child(art(&b.group))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .child(g.name.clone()),
                                        )
                                        .child(tally(g.members.len(), here, cx)),
                                )
                                .on_click(cx.listener(move |s, _, win, cx| {
                                    if !s.linked.open.contains(&ix)
                                        || !matches!(s.request.mode, TopologyMode::Estate { .. })
                                    {
                                        s.open_branch(ix, None, cx);
                                    }
                                    s.select_scope(scope, win, cx);
                                })),
                        ),
                );
            }
            &Entry::Resource(i) => {
                let r = &e.rows[i];
                let here = self.linked.row == Some(i);
                let quiet = on_row(here, p.secondary, cx);
                let nested = !b.directory.key.as_ref().is_some_and(|k| k.resources);
                item = item.pb_0().when(nested, |v| v.pl_10()).child(
                    row(("map-resource", i), here, cx)
                        .w_full()
                        .h_10()
                        .px_2()
                        .accessibility_label(r.resource.name.clone())
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(art(&b.icons[&r.resource.azure_type]))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(r.resource.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_xs()
                                                .text_color(quiet)
                                                .child(r.kind.clone()),
                                        ),
                                )
                                .when(!r.issues.is_empty(), |v| {
                                    v.child(
                                        Icon::new(IconName::TriangleAlert)
                                            .size(px(12.))
                                            .text_color(on_row(here, p.warning_text, cx)),
                                    )
                                    .child(tally(
                                        r.issues.len(),
                                        here,
                                        cx,
                                    ))
                                })
                                .when(!r.links.is_empty(), |v| {
                                    v.child(
                                        Icon::new(IconName::GitBranch)
                                            .size(px(12.))
                                            .text_color(quiet),
                                    )
                                    .child(tally(
                                        r.links.len(),
                                        here,
                                        cx,
                                    ))
                                }),
                        )
                        .on_click(cx.listener(move |s, _, win, cx| {
                            s.select_linked(i, cx);
                            s.sidebar_changed(win, cx);
                        })),
                );
            }
            Entry::Empty => {
                item = item.child(
                    div()
                        .p_2()
                        .text_color(p.secondary)
                        .child(t.search_empty.clone()),
                )
            }
            Entry::NoLinks => {
                item = item.child(
                    div()
                        .p_2()
                        .text_color(p.secondary)
                        .child(t.no_connections.clone()),
                )
            }
            Entry::Connections => item = item.child(caption(&t.connection_list, cx).px_2().py_1()),
            &Entry::Members(ix) => {
                if let Some(scene) = &self.scene {
                    item = item.child(caption(&scene.graph.nodes[ix].name, cx).px_2().py_1());
                }
            }
            &Entry::Member(ix, j) => {
                if let Some(scene) = &self.scene {
                    let id = scene.graph.nodes[ix].member_ids[j].clone();
                    let owner = self.owner.clone();
                    item = item.child(
                        row(("member", j), false, cx)
                            .w_full()
                            .justify_start()
                            .label(azdocs::model::short_name(&id).to_owned())
                            .on_click(move |_, w, cx| {
                                let _ = owner.update(cx, |s, cx| s.open_resource(&id, w, cx));
                            }),
                    );
                }
            }
            &Entry::Link(i, ref text) => {
                if let Some(scene) = &self.scene {
                    let l = &scene.graph.links[i];
                    let here = self.connection == Some(i);
                    item = item.child(
                        row(("line", i), here, cx)
                            .w_full()
                            .h_auto()
                            .p_2()
                            .accessibility_label(text.clone())
                            .child(
                                v_flex()
                                    .w_full()
                                    .child(div().truncate().child(text.clone()))
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .text_xs()
                                            .text_color(on_row(here, p.secondary, cx))
                                            .child(dot(on_row(
                                                here,
                                                kind_color(p, &l.kind_class),
                                                cx,
                                            )))
                                            .child(div().truncate().child(l.label.clone())),
                                    ),
                            )
                            .on_click(cx.listener(move |s, _, win, cx| {
                                s.trace(i, cx);
                                s.sidebar_changed(win, cx);
                            })),
                    );
                }
            }
        }
        item.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::Entry;
    use crate::shell::{
        Route,
        tests::{go, open},
    };
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[gpui_kit::test]
    fn unit_estate_views_keep_the_same_scrolled_tree_and_camera(cx: &mut TestAppContext) {
        let (window, shell) = crate::shell::tests::open_map(cx, 1380.);
        let maps = cx.update(|cx| shell.read(cx).workspace.as_ref().unwrap().maps.clone());
        for name in ["rg-network", "rg-app"] {
            cx.update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let ix = maps
                    .read(cx)
                    .estate
                    .groups
                    .iter()
                    .position(|g| g.name == name)
                    .unwrap();
                win.click(("map-group", ix), cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let m = maps.read(cx);
            let list = m.browser.directory.list.clone();
            let revision = m.revision;
            let cam = m.cam;
            list.scroll_to(gpui_kit::ListOffset {
                item_ix: 5,
                offset_in_item: gpui_kit::px(3.),
            });
            win.render_frame(cx);
            let offset = list.logical_scroll_top();
            assert!(offset.item_ix > 0);
            for mode in ["estate-inventory", "estate-split"] {
                win.click(mode, cx);
                win.render_frame(cx);
                let m = maps.read(cx);
                assert_eq!(m.linked.open.len(), 2);
                assert_eq!(m.browser.directory.list.logical_scroll_top(), offset);
                assert_eq!(m.revision, revision);
                assert_eq!((m.cam.x, m.cam.y, m.cam.z), (cam.x, cam.y, cam.z));
            }
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_inventory_tree_selection_keeps_search_and_scope_across_shortcuts(
        cx: &mut TestAppContext,
    ) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, Route::Estate, win, cx);
            win.click("toggle-tree", cx);
            win.click("map-search", cx);
            win.input("web-dev", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let ws = shell.read(cx).workspace.as_ref().unwrap();
            let ix = ws
                .estate
                .rows
                .iter()
                .position(|r| r.resource.name == "web-dev")
                .unwrap();
            let scope = crate::explorer::Scope::Group(ws.estate.rows[ix].group);
            win.click(("map-resource", ix), cx);
            assert!(win.find("copy-id").visible());
            for route in [Route::Explore, Route::Estate] {
                go(&shell, route, win, cx);
                win.render_frame(cx);
                let ws = shell.read(cx).workspace.as_ref().unwrap();
                assert_eq!(win.find("map-search").value(), Some("web-dev"));
                assert_eq!(ws.maps.read(cx).inventory_target(), (scope, Some(ix)));
                assert_eq!(ws.explorer.read(cx).linked_source().selected, Some(ix));
            }
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_keyboard_selection_resumes_in_inventory_after_map(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, Route::Estate, win, cx);
            let estate = shell.read(cx).workspace.as_ref().unwrap().estate.clone();
            let id = |i: usize| {
                gpui_kit::SharedString::from(format!("row-{}", estate.rows[i].resource.id))
            };
            win.click(id(0), cx);
            go(&shell, Route::Explore, win, cx);
            go(&shell, Route::Estate, win, cx);
            win.press("down", cx);
            assert_eq!(win.find(id(1)).selected(), Some(true));
            win.click("estate-split", cx);
            let m = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
            assert_eq!(m.linked.row, Some(1));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_inventory_preserves_connection_trace_and_sidebar_visibility(cx: &mut TestAppContext) {
        let (window, shell) = crate::shell::tests::open_map(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("map-lines", cx);
            win.click(("line", 0usize), cx);
            go(&shell, Route::Estate, win, cx);
            assert!(win.find(("line", 0usize)).visible());
            win.click("toggle-tree", cx);
            win.click("estate-split", cx);
            assert!(win.try_find("map-search").is_none());
            win.click("toggle-tree", cx);
            let m = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
            assert!(m.browser.connections);
            assert_eq!(m.connection, Some(0));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_inventory_filter_limits_linked_rows_and_keeps_their_network_context(
        cx: &mut TestAppContext,
    ) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, Route::Estate, win, cx);
            win.click(("signal", 1usize), cx);
            let ws = shell.read(cx).workspace.as_ref().unwrap();
            let ix = ws
                .estate
                .rows
                .iter()
                .position(|r| r.resource.name == "stprodapp01")
                .unwrap();
            let id =
                gpui_kit::SharedString::from(format!("row-{}", ws.estate.rows[ix].resource.id));
            win.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let ws = shell.read(cx).workspace.as_ref().unwrap();
            let m = ws.maps.read(cx);
            assert_eq!(m.linked.filtered.as_deref().map(Vec::len), Some(5));
            assert_eq!(m.linked.row, ws.explorer.read(cx).linked_source().selected);
            win.click("estate-split", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let maps = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
            let rows = &maps.browser.directory.items;
            assert!(matches!(rows.first(), Some(Entry::Resources(5))));
            assert!(rows[1..].iter().all(
                |r| matches!(r,Entry::Resource(i) if !maps.estate.rows[*i].issues.is_empty())
            ));
            assert_eq!(
                maps.estate.rows[maps.linked.row.unwrap()].resource.name,
                "stprodapp01"
            );
            go(&shell, Route::Estate, win, cx);
            assert!(win.find("copy-id").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_directory_search_reveals_matching_resource_and_survives_back(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, Route::Explore, win, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("toggle-tree", cx);
            win.click("map-search", cx);
            win.input("WEB-DEV", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
            let resource = maps.read(cx).estate.rows.iter()
                .position(|r| r.resource.name == "web-dev").unwrap();
            assert!(matches!(maps.read(cx).browser.directory.items.as_slice(),
                [Entry::Groups(1),Entry::Subscription(_),Entry::Group{expanded:true,..}, Entry::Resource(ix)] if *ix == resource));
            win.click(("map-resource", resource), cx);
        }).unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(
                shell.read(cx).previous(),
                Some(crate::shell::Route::Explore)
            );
            win.click("history-back", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(win.find("map-search").value(), Some("WEB-DEV"));
        })
        .unwrap();
    }
}
