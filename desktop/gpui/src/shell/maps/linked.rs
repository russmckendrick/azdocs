use super::*;
use explorer::Scope;

// Scene indices are transient. Only snapshot rows can be shared by the
// inventory and the topology, which can fold multiple resources into one node.
#[derive(Clone, Default)]
pub(in crate::shell) struct Linked {
    pub(super) row: Option<usize>,
    pub(super) filtered: Option<Arc<Vec<usize>>>,
    pub(super) open: std::collections::BTreeSet<usize>,
    pub(super) scope: Scope,
    pub(super) hide_dock: bool,
}

impl Maps {
    pub(in crate::shell) fn inventory_target(&self) -> (Scope, Option<usize>) {
        let mut scope = self.linked.scope;
        if let (Scope::Group(_), Some(i)) = (scope, self.linked.row) {
            scope = Scope::Group(self.estate.rows[i].group);
        }
        (scope, self.linked.row)
    }

    pub(in crate::shell) fn inspect_selection(&self, win: &mut Window, cx: &mut Context<Self>) {
        let (scope, row) = self.inventory_target();
        self.explorer
            .update(cx, |e, cx| e.inspect_linked(scope, row, win, cx));
    }

    pub(super) fn sidebar_changed(&self, win: &mut Window, cx: &mut Context<Self>) {
        if self.route == Route::Estate {
            self.inspect_selection(win, cx);
        }
    }

    // Table selection, including keyboard movement, updates the same tree used
    // by the map. A view change alone must never rebuild the scene or recenter it.
    pub(in crate::shell) fn sync_inventory(&mut self, cx: &mut Context<Self>) {
        let source = self.explorer.read(cx).linked_source();
        if self.linked.filtered != source.filtered {
            self.linked.filtered = source.filtered;
            self.invalidate_directory();
            cx.notify();
        }
        if (self.linked.scope, self.linked.row) == (source.scope, source.selected) {
            return;
        }

        let scope_changed = self.linked.scope != source.scope;
        if scope_changed {
            let subscriptions = match source.scope {
                Scope::Subscription(ix) => vec![self.estate.subscriptions[ix].id.clone()],
                Scope::Group(ix)
                    if self
                        .request
                        .scope
                        .subscriptions
                        .contains(&self.estate.groups[ix].subscription) =>
                {
                    self.request.scope.subscriptions.clone()
                }
                _ => vec![],
            };
            if self.request.scope.subscriptions != subscriptions {
                self.request.scope.subscriptions = subscriptions;
                let mut lanes = self.expanded_lanes().to_vec();
                for id in &self.request.scope.subscriptions {
                    if !lanes.contains(id) {
                        lanes.push(id.clone());
                    }
                }
                self.request.mode = TopologyMode::Estate {
                    expanded_subscriptions: lanes,
                };
                self.build(cx);
            }
        }
        self.active = None;
        self.connection = None;
        if let Some(ix) = source.selected {
            self.select_linked(ix, cx);
        } else if let Scope::Group(ix) = source.scope
            && scope_changed
            && !self.linked.open.contains(&ix)
        {
            self.open_branch(ix, None, cx);
        }
        self.linked.row = source.selected;
        self.linked.scope = source.scope;
        cx.notify();
    }

    fn node_for_row(&self, ix: usize) -> Option<usize> {
        let id = &self.estate.rows[ix].resource.id;
        let nodes = &self.scene.as_ref()?.graph.nodes;
        nodes
            .iter()
            .position(|n| n.resource_id.as_ref() == Some(id))
            .or_else(|| {
                nodes.iter().position(|n| {
                    n.lane.is_some()
                        && n.group_id.is_none()
                        && n.group_ids.is_empty()
                        && n.member_ids.contains(id)
                })
            })
    }

    pub(super) fn restore_linked_selection(&mut self, _cx: &mut Context<Self>) {
        if let Some(ix) = self.linked.row {
            self.active = self.node_for_row(ix);
            self.reveal_row(ix);
        }
    }

    pub(in crate::shell) fn select_linked(&mut self, ix: usize, cx: &mut Context<Self>) {
        let group = self.estate.rows[ix].group;
        if matches!(self.request.mode, TopologyMode::Estate { .. })
            && (!self.linked.open.contains(&group) || self.node_for_row(ix).is_none())
        {
            self.open_branch(group, Some(ix), cx);
            return;
        }
        if self.linked.filtered.is_none()
            && matches!(self.request.mode, TopologyMode::Estate { .. })
        {
            self.linked.scope = Scope::Group(group);
        }
        self.linked.row = Some(ix);
        self.linked.hide_dock = false;
        self.connection = None;
        if let Some(node) = self.node_for_row(ix) {
            self.active = Some(node);
            self.reveal_row(ix);
            if let Some(tile) = self.scene.as_ref().and_then(|s| s.layout.nodes[node]) {
                let (width, height) = self.view;
                let z = self.cam.z;
                if !self.cam.contains(tile, self.view) {
                    self.animate(Camera {
                        x: (width - tile.w * z) / 2. - tile.x * z,
                        y: (height - 62. - tile.h * z) / 2. - tile.y * z,
                        z,
                    });
                }
            }
        } else {
            // Following a peer outside an explicitly focused neighbourhood.
            self.neighbourhood(self.estate.rows[ix].resource.id.clone(), cx);
        }
        cx.notify()
    }

    pub(super) fn selection_panel(&self, width: f32, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let names = &w.gpui;
        let mut dock = h_flex()
            .flex_none()
            .px_3()
            .gap_3()
            .bg(p.panel)
            .border_t_1()
            .border_color(p.border);
        let toggle = Button::new("linked-dock")
            .small()
            .ghost()
            .icon(Icon::new(if self.linked.hide_dock {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            }))
            .tooltip(names.estate_dock.clone())
            .on_click(cx.listener(|s, _, _, cx| {
                s.linked.hide_dock ^= true;
                cx.notify()
            }));
        let Some(ix) = self.linked.row else {
            return div();
        };
        let row = &self.estate.rows[ix];
        if self.linked.hide_dock {
            return dock
                .h_8()
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_sm()
                        .child(row.resource.name.clone()),
                )
                .child(toggle);
        }
        let group = &self.estate.groups[row.group];
        let label = |name: String, detail: String| {
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(detail),
                )
        };
        dock = dock
            .h_16()
            .child(
                img(self.browser.icons[&row.resource.azure_type].clone())
                    .size_8()
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                label(
                    row.resource.name.clone(),
                    format!("{} · {}", row.kind, row.location),
                )
                .flex_1(),
            )
            .when(width > 800., |v| {
                v.child(
                    label(
                        group.name.clone(),
                        format!(
                            "{} {} · {} {}",
                            row.issues.len(),
                            w.common.plurals.finding.pick(row.issues.len()),
                            row.links.len(),
                            w.desktop.topology.relationship.pick(row.links.len())
                        ),
                    )
                    .flex_1(),
                )
            });
        let limit = if width >= 1080. {
            2
        } else if width > 685. {
            1
        } else {
            0
        };
        let peers: Vec<_> = row
            .links
            .iter()
            .filter_map(|l| self.estate.row_index(&l.peer).map(|j| (j, l)))
            .collect();
        for (i, &(peer, link)) in peers.iter().take(limit).enumerate() {
            let r = &self.estate.rows[peer];
            let edge = azdocs::labels::edge_label(link.kind, w);
            dock = dock.child(
                Button::new(("linked-peer", i))
                    .ghost()
                    .h_10()
                    .w(px(158.))
                    .tooltip(format!("{} · {edge}", r.resource.name))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(art(&self.browser.icons[&r.resource.azure_type]))
                            .child(label(r.resource.name.clone(), edge.to_owned()).flex_1()),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.select_linked(peer, cx))),
            );
        }
        if peers.len() > limit {
            dock = dock.child(caption(
                &azdocs::labels::fill(&w.gpui.tag_overflow, &[("count", &(peers.len() - limit))]),
                cx,
            ));
        }
        let owner = self.owner.clone();
        dock.child(
            Button::new("linked-focus")
                .icon(Icon::new(IconName::GitBranch))
                .tooltip(names.estate_focus.clone())
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.neighbourhood(s.estate.rows[ix].resource.id.clone(), cx)
                })),
        )
        .child(
            choice("linked-drawer", self.browser.inspecting, cx)
                .small()
                .toggled(self.browser.inspecting)
                .icon(Icon::new(IconName::PanelRight))
                .when(width > 980., |v| v.label(names.review_details.clone()))
                .tooltip(names.review_details.clone())
                .on_click(cx.listener(|s, _, _, cx| {
                    s.browser.inspecting ^= true;
                    cx.notify();
                })),
        )
        .child(
            Button::new("linked-inspect")
                .icon(Icon::new(IconName::ArrowUpRight))
                .when(width > 920., |v| v.label(names.estate_inspect.clone()))
                .tooltip(names.estate_inspect.clone())
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| s.estate_view(Route::Estate, win, cx));
                }),
        )
        .child(toggle)
    }
}

#[cfg(test)]
mod tests {
    use super::{Route, TopologyMode};
    use crate::shell::tests::open_map;
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    fn open_app_group(
        cx: &mut TestAppContext,
        width: f32,
    ) -> (
        gpui_kit::AnyWindowHandle,
        gpui_kit::Entity<crate::shell::Shell>,
    ) {
        let (window, shell) = open_map(cx, width);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let ws = shell.read(cx).workspace.as_ref().unwrap();
            let ix = ws
                .estate
                .groups
                .iter()
                .position(|g| g.name == "rg-app")
                .unwrap();
            win.click(("map-group", ix), cx);
        })
        .unwrap();
        cx.run_until_parked();
        (window, shell)
    }

    #[gpui_kit::test]
    fn unit_linked_selection_round_trips_through_inventory(cx: &mut TestAppContext) {
        let (window, shell) = open_app_group(cx, 1380.);
        let (maps, ix) = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let ws = shell.read(cx).workspace.as_ref().unwrap();
                let maps = ws.maps.clone();
                let ix = ws
                    .estate
                    .rows
                    .iter()
                    .position(|r| r.resource.name == "vm-app-01")
                    .unwrap();
                let scene = maps.read(cx).scene.as_ref().unwrap();
                for name in ["snet-app", "vnet-app", "rg-network"] {
                    assert!(scene.graph.nodes.iter().any(|node| node.name == name));
                }
                win.click(("map-resource", ix), cx);
                assert!(win.find("linked-focus").visible());
                assert_eq!(maps.read(cx).active, maps.read(cx).node_for_row(ix));
                assert!(maps.read(cx).active.is_some());
                (maps, ix)
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(maps.read(cx).linked.row, Some(ix));
            win.click("linked-inspect", cx);
            assert_eq!(shell.read(cx).route, Route::Estate);
            assert!(win.find("copy-id").visible());
            assert_eq!(
                shell
                    .read(cx)
                    .workspace
                    .as_ref()
                    .unwrap()
                    .explorer
                    .read(cx)
                    .linked_source()
                    .selected,
                Some(ix)
            );
            win.click("estate-split", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(maps.read(cx).linked.row, Some(ix));
            assert!(win.find("linked-inspect").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_map_click_updates_row_and_can_follow_a_peer(cx: &mut TestAppContext) {
        let (window, shell) = open_app_group(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let ws = shell.read(cx).workspace.as_ref().unwrap();
            let maps = ws.maps.clone();
            let ix = ws
                .estate
                .rows
                .iter()
                .position(|r| r.resource.name == "pe-sql")
                .unwrap();
            let node = maps.read(cx).node_for_row(ix).unwrap();
            win.click(("node", node), cx);
            assert_eq!(maps.read(cx).linked.row, Some(ix));
            win.click(("linked-peer", 0usize), cx);
            let m = maps.read(cx);
            assert!(
                m.estate.rows[ix]
                    .links
                    .iter()
                    .any(|l| m.estate.row_index(&l.peer) == m.linked.row)
            );
        })
        .unwrap();
    }
    #[gpui_kit::test]
    fn unit_folded_resource_stays_with_host_until_explicit_focus(cx: &mut TestAppContext) {
        let (window, shell) = open_app_group(cx, 1100.);
        let (maps, ix) = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let ws = shell.read(cx).workspace.as_ref().unwrap();
                let maps = ws.maps.clone();
                let ix = ws
                    .estate
                    .rows
                    .iter()
                    .position(|r| r.resource.name == "vm-app-01-nic")
                    .unwrap();
                let m = maps.read(cx);
                assert_eq!(
                    m.scene.as_ref().unwrap().graph.nodes[m.node_for_row(ix).unwrap()].name,
                    "vm-app-01"
                );
                m.reveal_row(ix);
                win.render_frame(cx);
                win.click(("map-resource", ix), cx);
                (maps, ix)
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let m = maps.read(cx);
            assert_eq!(m.linked.row, Some(ix));
            assert!(matches!(m.request.mode, TopologyMode::Estate { .. }));
            assert_eq!(m.active, m.node_for_row(ix));
            win.click("linked-focus", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let m = maps.read(cx);
            assert!(matches!(
                m.request.mode,
                TopologyMode::Neighbourhood { depth: 1, .. }
            ));
            assert!(m.active.is_some());
            assert!(win.find(("depth", 2usize)).visible());
        })
        .unwrap();
    }
}
