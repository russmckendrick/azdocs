use super::*;

pub(in crate::shell::maps) struct SubscriptionFrame {
    pub(in crate::shell::maps) bounds: Tile,
    lane: usize,
    summary: String,
}

fn summary(groups: usize, resources: usize, w: &Labels) -> String {
    let t = &w.desktop.topology;
    format!(
        "{} · {}",
        label(
            t.graph_extra.group_count.pick(groups),
            &[("count", &groups)]
        ),
        label(t.group_subtitle.pick(resources), &[("count", &resources)])
    )
}

// Keep the frame outside the logical graph. It affects the entry camera,
// but has no ports, connections or impact on the resource counts.
pub(in crate::shell::maps) fn frames(
    estate: &Estate,
    graph: &mut TopologyGraphDto,
    layout: &Layout,
    w: &Labels,
) -> Vec<SubscriptionFrame> {
    if graph.level != "estate" {
        return Vec::new();
    }
    let groups = estate
        .groups
        .iter()
        .map(|g| (&g.id, g))
        .collect::<BTreeMap<_, _>>();
    let lanes = graph
        .lanes
        .iter()
        .map(|l| (l.subscription_id.as_str(), l))
        .collect::<BTreeMap<_, _>>();
    let mut bounds = BTreeMap::<&str, Tile>::new();
    let mut bottom = 0.0_f32;
    for (node, tile) in graph.nodes.iter_mut().zip(&layout.nodes) {
        let (Some(id), Some(t)) = (node.lane.as_deref(), tile) else {
            continue;
        };
        bottom = bottom.max(t.y + t.h);
        if node.kind == "subscription" {
            if let Some(lane) = lanes.get(id) {
                node.subtitle = summary(lane.group_count, lane.resource_count, w);
            }
            continue;
        }
        if let [group_id] = node.group_ids.as_slice()
            && let Some(group) = groups.get(group_id)
        {
            node.name = group.name.clone();
            node.subtitle = label(
                w.desktop.topology.group_subtitle.pick(group.members.len()),
                &[("count", &group.members.len())],
            );
        } else if node.kind == "resource-group" {
            node.subtitle = label(
                w.desktop.topology.group_subtitle.pick(node.count),
                &[("count", &node.count)],
            );
        }
        bounds
            .entry(id)
            .and_modify(|b| {
                let right = (b.x + b.w).max(t.x + t.w);
                let base = (b.y + b.h).max(t.y + t.h);
                b.x = b.x.min(t.x);
                b.y = b.y.min(t.y);
                b.w = right - b.x;
                b.h = base - b.y;
            })
            .or_insert(*t);
    }
    graph
        .lanes
        .iter()
        .enumerate()
        .filter(|(_, l)| l.expanded)
        .map(|(lane, l)| {
            let bounds = if let Some(t) = bounds.get(l.subscription_id.as_str()) {
                let width = (t.w + 36.).max(320.);
                Tile {
                    x: t.x + (t.w - width) / 2.,
                    y: t.y - 62.,
                    w: width,
                    h: t.h + 80.,
                    entry: true,
                }
            } else {
                // Hiding unconnected groups can leave an entire subscription empty.
                // Retain its heading so it can still be collapsed.
                bottom += 92.;
                Tile {
                    x: 0.,
                    y: bottom - 54.,
                    w: 320.,
                    h: 54.,
                    entry: true,
                }
            };
            SubscriptionFrame {
                bounds,
                lane,
                summary: summary(l.group_count, l.resource_count, w),
            }
        })
        .collect()
}

impl Maps {
    pub(in crate::shell::maps) fn estate_root(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.focus_subscription(None, win, cx);
    }
    pub(super) fn focus_subscription(
        &mut self,
        id: Option<String>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remember_map(cx);
        if self.linked.filtered.is_some() {
            self.explorer
                .update(cx, |e, cx| e.clear_linked_filters(win, cx));
        }
        self.browser
            .query
            .update(cx, |q, cx| q.set_value("", win, cx));
        let subscriptions: Vec<_> = id.into_iter().collect();
        self.navigate_scoped(
            TopologyMode::Estate {
                expanded_subscriptions: subscriptions.clone(),
            },
            subscriptions,
            cx,
        );
    }
    pub(super) fn toggle_lane(&mut self, id: &str, cx: &mut Context<Self>) {
        self.remember_map(cx);
        let mut expanded = self.expanded_lanes().to_vec();
        if expanded.iter().any(|s| s == id) {
            expanded.retain(|s| s != id);
            self.linked
                .open
                .retain(|&ix| self.estate.groups[ix].subscription != id);
            if self
                .linked
                .row
                .is_some_and(|i| self.estate.groups[self.estate.rows[i].group].subscription == id)
            {
                self.linked.row = None;
            }
            if self.group_index().is_none() {
                self.linked.scope = self.filter_scope()
            }
        } else {
            expanded.push(id.to_owned())
        }
        self.request.mode = TopologyMode::Estate {
            expanded_subscriptions: expanded,
        };
        self.browser.connections = false;
        self.build(cx);
    }

    pub(super) fn draw_subscriptions(
        &self,
        stage: Stateful<Div>,
        scene: &Scene,
        cam: Camera,
        labels: &mut Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = palette(cx);
        let mut stage = stage;
        for frame in &scene.frames {
            let lane = &scene.graph.lanes[frame.lane];
            let b = frame.bounds;
            let pt = cam.point(b.x, b.y);
            let width = b.w * cam.z;
            let height = b.h * cam.z;
            stage = stage.child(
                div()
                    .absolute()
                    .left(pt.x)
                    .top(pt.y)
                    .w(px(width))
                    .h(px(height))
                    .bg(p.panel)
                    .rounded(px(16.))
                    .border(HAIR)
                    .border_color(p.border),
            );
            if width < 48. || cam.z < 0.4 {
                continue;
            }
            let id = lane.subscription_id.clone();
            let hint = label(
                &words(cx).desktop.topology.graph.lane_expanded,
                &[("name", &lane.name), ("groups", &lane.group_count)],
            );
            let header = h_flex()
                .id(("subscription-frame", frame.lane))
                .test_support()
                .role(Role::Button)
                .aria_label(hint)
                .absolute()
                .left(pt.x + px(3.))
                .top(pt.y + px(3.))
                .w(px(width - 6.))
                .h(px((53. * cam.z - 6.).min(60.)))
                .px_3()
                .gap_2()
                .rounded(px(13.))
                .overflow_hidden()
                .cursor_pointer()
                .hover(|v| v.bg(p.hover))
                .when(width >= 120., |v| v.child(art(&self.browser.subscription)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(lane.name.clone()),
                )
                .when(width > 310., |v| {
                    v.child(
                        div()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(frame.summary.clone()),
                    )
                })
                .child(
                    Icon::new(IconName::ChevronDown)
                        .small()
                        .text_color(p.secondary),
                )
                .on_click(cx.listener(move |s, _, _, cx| s.toggle_lane(&id, cx)));
            labels.push(header.into_any_element());
        }
        for &i in scene.children.keys() {
            let Some(b) = scene.layout.nodes[i] else {
                continue;
            };
            let n = &scene.graph.nodes[i];
            let pt = cam.point(b.x, b.y);
            let width = b.w * cam.z;
            stage = stage.child(
                div()
                    .absolute()
                    .left(pt.x)
                    .top(pt.y)
                    .w(px(width))
                    .h(px(b.h * cam.z))
                    .rounded(px(12.))
                    .bg(p.graph_canvas)
                    .border(if self.active == Some(i) { px(2.) } else { HAIR })
                    .border_color(if self.active == Some(i) {
                        p.accent
                    } else {
                        p.node_border
                    }),
            );
            if width < 44. {
                continue;
            }
            let header = h_flex()
                .id(("node", i))
                .test_support()
                .role(Role::Button)
                .aria_label(n.name.clone())
                .absolute()
                .left(pt.x + px(2.))
                .top(pt.y + px(2.))
                .w(px(width - 4.))
                .h(px((42. * cam.z).clamp(16., 48.)))
                .rounded(px(10.))
                .px_2()
                .gap_2()
                .overflow_hidden()
                .cursor_pointer()
                .hover(|v| v.bg(p.hover))
                .child(
                    Icon::new(IconName::ChevronDown)
                        .small()
                        .text_color(p.secondary),
                )
                .when(width > 120., |v| v.child(art(&self.browser.group)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.name.clone()),
                )
                .when(width > 225., |v| {
                    v.child(
                        div()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(n.subtitle.clone()),
                    )
                })
                .on_click(cx.listener(move |s, _, w, cx| s.node(i, true, w, cx)));
            labels.push(header.into_any_element());
        }
        stage
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Estate, Labels, Source, TopologyMode, TopologyRequest, layout};
    use crate::shell::tests::open_map;
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[test]
    fn unit_subscription_frames_contain_only_their_own_groups() {
        let words = Labels::builtin().unwrap();
        let estate = Estate::load(Source::default(), &words).unwrap();
        let expanded = estate.subscriptions.iter().map(|s| s.id.clone()).collect();
        let scene = layout(
            &estate,
            TopologyRequest {
                mode: TopologyMode::Estate {
                    expanded_subscriptions: expanded,
                },
                snapshot_id: None,
                scope: Default::default(),
            },
            &words,
            1084.,
            640.,
        )
        .unwrap();
        assert_eq!(scene.frames.len(), 2);
        for f in &scene.frames {
            let lane = &scene.graph.lanes[f.lane];
            let b = f.bounds;
            for (n, tile) in scene.graph.nodes.iter().zip(scene.layout.nodes.iter()) {
                let t = tile.unwrap();
                let inside = t.x >= b.x
                    && t.x + t.w <= b.x + b.w
                    && t.y >= b.y + 53.
                    && t.y + t.h <= b.y + b.h;
                assert_eq!(inside, n.lane.as_ref() == Some(&lane.subscription_id));
            }
        }
    }

    #[gpui_kit::test]
    fn unit_subscription_remains_navigable_when_its_groups_are_hidden(cx: &mut TestAppContext) {
        let (window, shell) = open_map(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("map-scope", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let (maps, lane) = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
                let graph = &maps.read(cx).scene.as_ref().unwrap().graph;
                let i = graph
                    .nodes
                    .iter()
                    .position(|n| n.name == "Development")
                    .unwrap();
                let lane = graph
                    .lanes
                    .iter()
                    .position(|l| l.name == "Development")
                    .unwrap();
                assert_eq!(graph.nodes[i].subtitle, "1 group · 2 resources");
                win.click(("node", i), cx);
                (maps, lane)
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(
                maps.read(cx)
                    .scene
                    .as_ref()
                    .unwrap()
                    .graph
                    .nodes
                    .iter()
                    .any(|n| n.name == "rg-dev")
            );
            win.click("unconnected", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(
                maps.read(cx)
                    .scene
                    .as_ref()
                    .unwrap()
                    .graph
                    .counts
                    .hidden_by_filter,
                1
            );
            win.click(("subscription-frame", lane), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| assert!(maps.read(cx).scene.as_ref().unwrap().frames.is_empty()));
    }

    #[gpui_kit::test]
    fn unit_breadcrumbs_and_back_restore_subscription_scope(cx: &mut TestAppContext) {
        let (window, shell) = open_map(cx, 1100.);
        let maps = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let ws = shell.read(cx).workspace.as_ref().unwrap();
                let ix = ws
                    .estate
                    .groups
                    .iter()
                    .position(|g| g.name == "rg-app")
                    .unwrap();
                win.click(("map-group", ix), cx);
                win.render_frame(cx);
                win.click("sub-crumb", cx);
                shell.read(cx).workspace.as_ref().unwrap().maps.clone()
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let scene = maps.read(cx).scene.as_ref().unwrap();
            assert_eq!(scene.graph.lanes.len(), 1);
            assert_eq!(scene.graph.lanes[0].name, "Production");
            assert_eq!(scene.frames.len(), 1);
            win.click("map-scope", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(maps.read(cx).scene.as_ref().unwrap().graph.lanes.len(), 2);
            win.click("history-back", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let scene = maps.read(cx).scene.as_ref().unwrap();
            assert_eq!(scene.graph.lanes.len(), 1);
            let i = scene
                .graph
                .nodes
                .iter()
                .position(|n| n.name == "rg-app")
                .unwrap();
            win.click(("node", i), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            assert!(
                maps.read(cx)
                    .scene
                    .as_ref()
                    .unwrap()
                    .graph
                    .nodes
                    .iter()
                    .any(|n| n.name == "snet-app")
            )
        });
    }
}
