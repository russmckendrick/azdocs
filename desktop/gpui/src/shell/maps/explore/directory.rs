use super::*;

#[derive(PartialEq)]
struct DirectoryKey {
    revision: u64,
    query: SharedString,
    connections: bool,
    pending: bool,
    active: Option<usize>,
}

enum Entry {
    Groups(usize),
    Group {
        index: usize,
        subscription: usize,
        expanded: bool,
    },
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
    pub(super) selected: Option<usize>,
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
        groups.sort_by_key(|&(ix, _)| {
            let g = &estate.groups[ix];
            (&g.subscription, &g.name, &g.id)
        });
        Self {
            groups,
            key: None,
            items: Vec::new(),
            selected: None,
            list: ListState::new(0, ListAlignment::Top, px(64.)),
            restore: None,
        }
    }

    fn groups(&mut self, estate: &Estate, subscriptions: &[String], needle: &str) {
        let mut count = 0;
        self.items.push(Entry::Groups(0));
        for &(index, subscription) in &self.groups {
            let g = &estate.groups[index];
            if !subscriptions.is_empty() && !subscriptions.contains(&g.subscription) {
                continue;
            }
            count += 1;
            let expanded = self.selected == Some(index) || !needle.is_empty();
            let matches = needle.is_empty()
                || g.name.to_lowercase().contains(needle)
                || estate.subscriptions[subscription]
                    .name
                    .to_lowercase()
                    .contains(needle);
            let start = self.items.len();
            self.items.push(Entry::Group {
                index,
                subscription,
                expanded,
            });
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
            }
        }
        self.items[0] = Entry::Groups(count);
        if self.items.len() == 1 {
            self.items.push(Entry::Empty);
        }
    }

    fn links(&mut self, graph: &TopologyGraphDto, active: Option<usize>, needle: &str) {
        if let Some(ix) = active {
            self.items.push(Entry::Members(ix));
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

impl Maps {
    pub(super) fn prepare_directory(&mut self, cx: &App) {
        let connections = self.browser.connections;
        // A build changes revision before its scene arrives. The connection
        // indices must be regenerated again when the pending scene lands.
        let key = DirectoryKey {
            revision: self.revision,
            query: self.browser.query.read(cx).value(),
            connections,
            pending: connections && self.pending.is_some(),
            active: if connections { self.active } else { None },
        };
        if self.browser.directory.key.as_ref() == Some(&key)
            && (key.pending || self.browser.directory.restore.is_none())
        {
            return;
        }
        let selected = self.group_index();
        let directory = &mut self.browser.directory;
        let needle = key.query.trim().to_lowercase();
        let reset = directory
            .key
            .as_ref()
            .is_none_or(|prev| prev.query != key.query || prev.connections != key.connections);
        let offset = directory.list.logical_scroll_top();
        directory.selected = selected;
        directory.items.clear();
        if connections {
            if let Some(scene) = &self.scene {
                directory.links(&scene.graph, self.active, &needle);
            }
        } else {
            directory.groups(&self.estate, &self.request.scope.subscriptions, &needle);
        }
        directory.list.reset(directory.items.len());
        if !key.pending
            && let Some(restore) = directory.restore.take()
        {
            directory.list.scroll_to(restore);
        } else if !reset {
            directory.list.scroll_to(offset);
        }
        directory.key = Some(key);
    }

    pub(super) fn directory_item(&self, pos: usize, cx: &Context<Self>) -> AnyElement {
        let d = &words(cx).desktop;
        let t = &d.topology;
        let p = palette(cx);
        let e = &self.estate;
        let b = &self.browser;
        let mut row = v_flex().w_full().pb_1();
        match &b.directory.items[pos] {
            Entry::Groups(total) => {
                row = row.child(
                    h_flex()
                        .p_2()
                        .justify_between()
                        .child(caption(&d.overview.resource_groups, cx))
                        .child(count(*total, cx)),
                )
            }
            &Entry::Group {
                index: ix,
                subscription,
                expanded,
            } => {
                let g = &e.groups[ix];
                let sub = &e.subscriptions[subscription].name;
                let active = b.directory.selected == Some(ix);
                row = row.child(
                    choice(("map-group", ix), active, cx)
                        .w_full()
                        .h_12()
                        .px_2()
                        .accessibility_label(g.name.clone())
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(
                                    Icon::new(if expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .small(),
                                )
                                .child(art(&b.group))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(g.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_color(p.secondary)
                                                .text_xs()
                                                .child(sub.to_owned()),
                                        ),
                                )
                                .child(count(g.members.len(), cx)),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.navigate(
                                TopologyMode::Group {
                                    group_id: s.estate.groups[ix].id.clone(),
                                },
                                cx,
                            )
                        })),
                );
            }
            &Entry::Resource(i) => {
                let r = &e.rows[i];
                let current = matches!(&self.request.mode,TopologyMode::Neighbourhood{resource_id,..} if resource_id==&r.resource.id);
                row = row.pb_0().child(
                    v_flex()
                        .ml_4()
                        .pl_1()
                        .border_l_1()
                        .border_color(p.border)
                        .child(
                            choice(("map-resource", i), current, cx)
                                .w_full()
                                .small()
                                .h_8()
                                .accessibility_label(r.resource.name.clone())
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .child(art(&b.icons[&r.resource.azure_type]))
                                        .child(
                                            div()
                                                .truncate()
                                                .flex_1()
                                                .child(r.resource.name.clone()),
                                        )
                                        .when(!r.links.is_empty(), |v| {
                                            v.child(
                                                Icon::new(IconName::GitBranch)
                                                    .small()
                                                    .text_color(p.secondary),
                                            )
                                            .child(r.links.len().to_string())
                                        }),
                                )
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.neighbourhood(s.estate.rows[i].resource.id.clone(), cx)
                                })),
                        ),
                );
            }
            Entry::Empty => row = row.child(t.search_empty.clone()),
            Entry::NoLinks => {
                row = row.child(
                    div()
                        .p_2()
                        .text_color(p.secondary)
                        .child(t.no_connections.clone()),
                )
            }
            Entry::Connections => row = row.child(caption(&t.connection_list, cx)),
            &Entry::Members(ix) => {
                if let Some(scene) = &self.scene {
                    row = row.child(caption(&scene.graph.nodes[ix].name, cx));
                }
            }
            &Entry::Member(ix, j) => {
                if let Some(scene) = &self.scene {
                    let id = scene.graph.nodes[ix].member_ids[j].clone();
                    let owner = self.owner.clone();
                    row = row.child(
                        Button::new(("member", j))
                            .ghost()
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
                    row = row.child(
                        choice(("line", i), self.connection == Some(i), cx)
                            .w_full()
                            .h_auto()
                            .p_2()
                            .accessibility_label(text.clone())
                            .child(
                                v_flex()
                                    .w_full()
                                    .child(div().truncate().child(text.clone()))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(kind_color(p, &l.kind_class))
                                            .child(l.label.clone()),
                                    ),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| s.trace(i, cx))),
                    );
                }
            }
        }
        row.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::Entry;
    use crate::shell::tests::open;
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[gpui_kit::test]
    fn unit_directory_search_reveals_matching_resource_and_survives_back(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("secondary-3", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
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
                [Entry::Groups(_),Entry::Group{expanded:true,..}, Entry::Resource(ix)] if *ix == resource));
            win.click(("map-resource", resource), cx);
            win.click("back", cx);
        }).unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(win.find("map-search").value(), Some("WEB-DEV"));
        })
        .unwrap();
    }
}
