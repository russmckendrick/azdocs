use super::*;
use gpui_kit::component::Disableable;
use model::Node;

impl Explorer {
    pub(super) fn scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.model.filters.scope = scope;
        self.model.selection.clear();
        if let Scope::Subscription(ix) = scope {
            self.model.expanded_subs.insert(ix);
        }
        if let Scope::Group(ix) = scope {
            self.model.expanded_groups.insert(ix);
        }
        self.model.tree(&self.scope_search.read(cx).value());
        self.refresh(cx);
    }
    fn tree_row(&self, node: Node, cx: &Context<Self>) -> Div {
        let m = &self.model;
        let e = &m.estate;
        let p = palette(cx);
        let w = &words(cx).desktop.estate;
        let (id, label, scope, expanded, icon, total) = match node {
            Node::Subscription(ix) => {
                let sub = &e.subscriptions[ix];
                (
                    &sub.id,
                    &sub.name,
                    Scope::Subscription(ix),
                    m.expanded_subs.contains(&ix) || !self.scope_search.read(cx).value().is_empty(),
                    &self.subscription_icon,
                    sub.count,
                )
            }
            Node::Group(ix) => {
                let g = &e.groups[ix];
                (
                    &g.id,
                    &g.name,
                    Scope::Group(ix),
                    m.expanded_groups.contains(&ix),
                    &self.group_icon,
                    g.members.len(),
                )
            }
            Node::Resource(ix) => {
                let r = &e.rows[ix];
                return h_flex().w_full().pl_10().h_9().child(
                    choice(
                        SharedString::from(format!("resource-{}", r.resource.id)),
                        m.selection.rows.contains(&ix),
                        cx,
                    )
                    .w_full()
                    .accessibility_label(r.resource.name.clone())
                    .tooltip(r.resource.name.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(art(&self.icons[&r.resource.azure_type]))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_xs()
                                    .child(r.resource.name.clone()),
                            )
                            .when(!r.issues.is_empty(), |v| {
                                v.child(
                                    div().text_color(p.danger).child(r.issues.len().to_string()),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |s, _, window, cx| {
                        if !s.model.results.visible.contains(&ix) {
                            s.reset(window, cx);
                            s.scope(Scope::Group(s.model.estate.rows[ix].group), cx);
                        }
                        s.select(ix, window, cx);
                    })),
                );
            }
        };
        let toggle_label = fill(
            if expanded { &w.collapse } else { &w.expand },
            &[("name", label)],
        );
        let disabled = match node {
            Node::Subscription(ix) => {
                e.subscriptions[ix].groups.is_empty()
                    || !self.scope_search.read(cx).value().is_empty()
            }
            _ => total == 0,
        };
        h_flex()
            .w_full()
            .h_9()
            .when(matches!(node, Node::Group(_)), |v| v.pl_4())
            .child(
                Button::new(SharedString::from(format!("expand-{id}")))
                    .ghost()
                    .small()
                    .disabled(disabled)
                    .accessibility_label(toggle_label)
                    .icon(Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let (open, ix) = match node {
                            Node::Group(ix) => (&mut s.model.expanded_groups, ix),
                            Node::Subscription(ix) => (&mut s.model.expanded_subs, ix),
                            Node::Resource(_) => return,
                        };
                        if !open.remove(&ix) {
                            open.insert(ix);
                        }
                        s.model.tree(&s.scope_search.read(cx).value());
                        cx.notify();
                    })),
            )
            .child(
                choice(
                    SharedString::from(format!("scope-{id}")),
                    m.filters.scope == scope,
                    cx,
                )
                .flex_1()
                .min_w_0()
                .px_2()
                .accessibility_label(label.clone())
                .tooltip(label.clone())
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(art(icon))
                        .child(div().flex_1().truncate().child(label.clone()))
                        .child(count(total, cx)),
                )
                .on_click(cx.listener(move |s, _, _, cx| s.scope(scope, cx))),
            )
    }

    pub(super) fn sidebar(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let e = &w.desktop.estate;
        let list = uniform_list(
            "hierarchy",
            self.model.nodes.len(),
            cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| s.tree_row(s.model.nodes[pos], cx))
                    .collect()
            }),
        )
        .track_scroll(&self.tree_scroll)
        .size_full();
        v_flex()
            .flex_none()
            .w(if narrow { rems(15.) } else { rems(18.) })
            .bg(p.panel)
            .border_r_1()
            .border_color(p.border)
            .child(
                v_flex()
                    .p_4()
                    .gap_3()
                    .child(
                        h_flex()
                            .rounded_lg()
                            .bg(p.canvas)
                            .p_1()
                            .child(
                                choice("resources-tab", true, cx)
                                    .small()
                                    .flex_1()
                                    .icon(Icon::new(IconName::Layers))
                                    .label(e.tab_resources.clone())
                                    .on_click(cx.listener(|s, _, w, cx| s.reset(w, cx))),
                            )
                            .child(
                                Button::new("queries-tab")
                                    .ghost()
                                    .small()
                                    .flex_1()
                                    .label(w.desktop.nav.inventory.clone())
                                    .on_click(|_, window, cx| {
                                        window.dispatch_action(Box::new(crate::ShowQueries), cx)
                                    }),
                            ),
                    )
                    .child(search("scope-search", &self.scope_search, &e.scope_search))
                    .child(
                        choice("all", self.model.filters.scope == Scope::All, cx)
                            .w_full()
                            .h_9()
                            .accessibility_label(e.entire_estate.clone())
                            .child(
                                h_flex()
                                    .gap_2()
                                    .w_full()
                                    .child(art(&self.all_icon))
                                    .child(div().flex_1().child(e.entire_estate.clone()))
                                    .child(count(self.model.estate.rows.len(), cx)),
                            )
                            .on_click(cx.listener(|s, _, _, cx| s.scope(Scope::All, cx))),
                    ),
            )
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .border_t_1()
                    .border_color(p.line)
                    .justify_between()
                    .child(caption(&w.common.columns.subscriptions, cx))
                    .child(self.model.estate.subscriptions.len().to_string()),
            )
            .child(
                div()
                    .relative()
                    .px_2()
                    .min_h_0()
                    .flex_1()
                    .child(list)
                    .vertical_scrollbar(&self.tree_scroll),
            )
    }
}
