mod clipboard;
mod history;
mod inspector;
mod model;
mod table;
mod tree;

use crate::{
    components::*,
    data::Estate,
    theme::{palette, words},
};
use azdocs::{diagram::icons::svg_bytes, labels::fill};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, InputState},
        scroll::ScrollableElement,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
pub(crate) use history::ExplorerHistory;
use model::{Filters, Model, Scope, Signal, Sort};
use std::{collections::HashMap, sync::Arc};

pub(crate) struct Explore(pub crate::topology::TopologyMode);
impl EventEmitter<Explore> for Explorer {}

pub(crate) struct Explorer {
    model: Model,
    search: Entity<InputState>,
    scope_search: Entity<InputState>,
    local: Entity<InputState>,
    _local_changes: Subscription,
    table_focus: FocusHandle,
    columns: table::ColumnWidths,
    scroll: UniformListScrollHandle,
    tree_scroll: UniformListScrollHandle,
    breakdown: bool,
    pages: [usize; 2],
    nav: bool,
    icons: HashMap<String, Arc<Image>>,
    kind_icons: HashMap<String, Arc<Image>>,
    pub subscription_icon: Arc<Image>,
    group_icon: Arc<Image>,
    all_icon: Arc<Image>,
    _scope_changes: Subscription,
}

impl Explorer {
    pub fn new(
        estate: Arc<Estate>,
        search: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = words(cx).desktop.estate.scope_search.clone();
        let scope_search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let changes = cx.subscribe(&scope_search, |s, state, event, cx| {
            if matches!(event, InputEvent::Change) {
                s.model.tree(&state.read(cx).value());
                s.tree_scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        let placeholder = words(cx).desktop.estate.resource_search.clone();
        let local = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let local_changes =
            cx.subscribe_in(&local, window, |s, input, event, window, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().trim().to_lowercase();
                    if value != s.model.filters.local {
                        s.model.filters.local = value;
                        s.refresh(cx)
                    }
                }
                InputEvent::PressEnter { .. } => s.open_first(window, cx),
                _ => {}
            });
        let mut icons = HashMap::new();
        let mut kind_icons = HashMap::new();
        for row in &estate.rows {
            let icon = icons
                .entry(row.resource.azure_type.clone())
                .or_insert_with(|| artwork(svg_bytes(&row.resource.azure_type)));
            kind_icons
                .entry(row.kind.clone())
                .or_insert_with(|| icon.clone());
        }
        Self {
            model: Model::new(estate),
            search,
            scope_search,
            local,
            _local_changes: local_changes,
            table_focus: cx.focus_handle().tab_stop(true),
            columns: table::ColumnWidths::default(),
            scroll: UniformListScrollHandle::new(),
            tree_scroll: UniformListScrollHandle::new(),
            breakdown: true,
            pages: [0; 2],
            nav: true,
            icons,
            kind_icons,
            _scope_changes: changes,
            subscription_icon: crate::components::subscription_art(),
            group_icon: crate::components::group_art(),
            all_icon: artwork(
                include_bytes!(
                    "../../../../data/icons/general/10001-icon-service-All-Resources.svg"
                )
                .to_vec(),
            ),
        }
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.pages = [0; 2];
        self.model.filter();
        let pos = self
            .model
            .selection
            .active
            .and_then(|ix| self.model.results.visible.iter().position(|&i| i == ix));
        self.scroll
            .scroll_to_item(pos.unwrap_or(0), ScrollStrategy::Top);
        cx.notify();
    }
    pub fn group(
        &mut self,
        ix: usize,
        layer: usize,
        missing_key: Option<String>,
        kind: Option<String>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reset(win, cx);
        let group = &self.model.estate.groups[ix];
        if let Some(sub) = self
            .model
            .estate
            .subscriptions
            .iter()
            .position(|s| s.id == group.subscription)
        {
            self.model.expanded_subs.insert(sub);
        }
        self.model.filters.signal = match layer {
            1 => Signal::Issues,
            2 if missing_key.is_none() => Signal::Untagged,
            _ => Signal::All,
        };
        self.model.filters.missing_key = missing_key;
        self.model.filters.kind = kind;
        self.scope(Scope::Group(ix), cx);
    }
    pub fn atlas_type(
        &mut self,
        scope: Option<usize>,
        kind: String,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_scope(scope, win, cx);
        self.model.filters.kind = Some(kind);
        self.model.selection.clear();
        self.refresh(cx);
    }
    pub fn show_scope(&mut self, scope: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.reset(w, cx);
        if let Some(ix) = scope {
            self.jump(ix, w, cx);
        }
        cx.notify();
    }
    pub fn jump(&mut self, sub: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.local.update(cx, |s, cx| s.set_value("", window, cx));
        self.scope_search
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.model.filters = Filters {
            scope: Scope::Subscription(sub),
            ..Filters::default()
        };
        self.model.expanded_subs.insert(sub);
        self.model.tree(&self.scope_search.read(cx).value());
        self.model.selection.clear();
        self.refresh(cx);
    }
    pub fn search(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let needle = query.trim().to_lowercase();
        if needle == self.model.filters.search {
            return;
        }
        if !self.local.read(cx).value().is_empty() {
            self.local.update(cx, |s, cx| s.set_value("", window, cx));
        }
        // The frame search always spans the whole snapshot.
        self.model.filters = Filters {
            search: needle,
            ..Filters::default()
        };
        self.model.selection.clear();
        self.refresh(cx);
    }
    pub fn tag(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.model.selection.clear();
        self.model.filters.tag = Some((key, None));
        self.refresh(cx)
    }
    pub fn location(&mut self, location: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.model.selection.clear();
        self.model.filters.location = Some(location);
        self.refresh(cx);
    }
    pub fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(&ix) = self.model.results.visible.first() {
            self.select(ix, window, cx);
        }
    }
    pub fn open_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.select(ix, window, cx);
    }
    fn select(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pos) = self.model.results.visible.iter().position(|&i| i == ix) {
            self.choose_row(pos, false, false, window, cx);
        }
    }
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.model.selection.clear();
        cx.notify();
    }
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.filters = Filters::default();
        self.local.update(cx, |s, cx| s.set_value("", window, cx));
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.refresh(cx);
    }
    fn header(&self, compact: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = &words(cx).desktop.estate;
        let m = &self.model;
        let e = &m.estate;
        let (name, icon) = match m.filters.scope {
            Scope::All => (&w.entire_estate, &self.all_icon),
            Scope::Subscription(ix) => (&e.subscriptions[ix].name, &self.subscription_icon),
            Scope::Group(ix) => (&e.groups[ix].name, &self.group_icon),
        };
        let summary = fill(
            &w.of_total,
            &[
                ("count", &m.results.visible.len()),
                ("total", &e.rows.len()),
            ],
        );
        let reset = m.filters.scope != Scope::All
            || m.filters.signal != Signal::All
            || m.filters.kind.is_some()
            || m.filters.location.is_some()
            || m.filters.tag.is_some()
            || m.filters.missing_key.is_some()
            || !m.filters.search.is_empty()
            || !m.filters.local.is_empty();
        let buttons = [
            (Signal::All, &w.all, IconName::ChartPie),
            (Signal::Issues, &w.with_findings, IconName::TriangleAlert),
            (Signal::Linked, &w.linked, IconName::GitBranch),
            (Signal::Untagged, &w.untagged, IconName::Tags),
        ];
        v_flex()
            .flex_none()
            .gap_3()
            .p_4()
            .bg(p.canvas)
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Button::new("toggle-tree")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::PanelLeft))
                            .accessibility_label(w.toggle_navigation.clone())
                            .tooltip(w.toggle_navigation.clone())
                            .on_click(cx.listener(|s, _, window, cx| {
                                if window.viewport_size().width < window.rem_size() * 72.
                                    && s.model.selection.clear().is_some()
                                {
                                    s.nav = true;
                                } else {
                                    s.nav = !s.nav;
                                }
                                cx.notify();
                            })),
                    )
                    .child(img(icon.clone()).size_8().object_fit(ObjectFit::Contain))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .when(!compact && m.filters.scope != Scope::All, |v| {
                                v.child(
                                    h_flex()
                                        .gap_1()
                                        .text_xs()
                                        .text_color(p.accent)
                                        .child(
                                            Button::new("crumb-all")
                                                .ghost()
                                                .xsmall()
                                                .label(w.entire_estate.clone())
                                                .on_click(
                                                    cx.listener(|s, _, win, cx| s.reset(win, cx)),
                                                ),
                                        )
                                        .when_some(
                                            match m.filters.scope {
                                                Scope::Group(g) => {
                                                    e.subscriptions.iter().position(|sub| {
                                                        sub.id == e.groups[g].subscription
                                                    })
                                                }
                                                _ => None,
                                            },
                                            |v, i| {
                                                v.child(Icon::new(IconName::ChevronRight).small())
                                                    .child(
                                                        Button::new("crumb-sub")
                                                            .ghost()
                                                            .xsmall()
                                                            .label(e.subscriptions[i].name.clone())
                                                            .on_click(cx.listener(
                                                                move |s, _, win, cx| {
                                                                    s.jump(i, win, cx)
                                                                },
                                                            )),
                                                    )
                                            },
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(name.clone()),
                            )
                            .child(div().text_xs().text_color(p.secondary).child(summary)),
                    )
                    .when(!m.selection.rows.is_empty(), |row| {
                        let words = &words(cx).gpui;
                        let label = fill(&words.copy_rows, &[("count", &m.selection.rows.len())]);
                        row.child(
                            Button::new("copy-rows")
                                .small()
                                .ghost()
                                .icon(Icon::new(IconName::Copy))
                                .accessibility_label(label.clone())
                                .tooltip(words.copy_rows_hint.clone())
                                .when(!compact, |b| b.label(label))
                                .on_click(cx.listener(|s, _, window, cx| {
                                    s.copy_selection(cx);
                                    s.table_focus.focus(window, cx);
                                })),
                        )
                    })
                    .when_some(
                        match m.filters.scope {
                            Scope::Group(ix) => Some(e.groups[ix].id.clone()),
                            _ => None,
                        },
                        |row, id| {
                            row.child(
                                primary("explore-group")
                                    .small()
                                    .icon(Icon::new(IconName::Network))
                                    .label(words(cx).desktop.nav.topology.clone())
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(Explore(crate::topology::TopologyMode::Group {
                                            group_id: id.clone(),
                                        }))
                                    })),
                            )
                        },
                    )
                    .when(reset, |row| {
                        row.child(
                            Button::new("clear")
                                .ghost()
                                .small()
                                .label(w.clear_filters.clone())
                                .on_click(cx.listener(|s, _, window, cx| s.reset(window, cx))),
                        )
                    })
                    .child(
                        Button::new("breakdown")
                            .ghost()
                            .icon(Icon::new(IconName::PanelRight))
                            .accessibility_label(w.breakdown.clone())
                            .tooltip(if self.breakdown {
                                w.hide_breakdown.clone()
                            } else {
                                w.show_breakdown.clone()
                            })
                            .on_click(cx.listener(|s, _, _, cx| {
                                if s.model.selection.clear().is_some() {
                                    s.breakdown = true
                                } else {
                                    s.breakdown = !s.breakdown
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .children(buttons.into_iter().map(|(signal, label, icon)| {
                        let n = m.results.counts[signal as usize];
                        let selected = signal == m.filters.signal;
                        choice(("signal", signal as usize), selected, cx)
                            .small()
                            .h_8()
                            .accessibility_label(label.clone())
                            .icon(Icon::new(icon).text_color(match signal {
                                Signal::Issues => p.warning,
                                Signal::Linked => p.success,
                                _ if selected => p.accent,
                                _ => p.secondary,
                            }))
                            .when(!compact || selected, |b| b.label(label.clone()))
                            .tooltip(label.clone())
                            .child(count(n, cx))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.model.filters.signal = signal;
                                s.refresh(cx);
                            }))
                    })),
            )
            .child(self.filters(cx))
    }

    fn filters(&self, cx: &Context<Self>) -> Div {
        let w = &words(cx).desktop.estate;
        let m = &self.model;
        let f = &m.filters;
        let choices = |all: &String,
                       options: &std::collections::BTreeSet<String>,
                       current: &Option<String>| {
            std::iter::once((all.clone(), None, current.is_none()))
                .chain(
                    options
                        .iter()
                        .map(|v| (v.clone(), Some(v.clone()), current.as_ref() == Some(v))),
                )
                .collect()
        };
        let kinds = choices(&w.all_types, &m.types, &f.kind);
        let locations = choices(&w.all_locations, &m.locations, &f.location);
        let missing = f
            .missing_key
            .as_ref()
            .map(|key| fill(&words(cx).gpui.atlas_missing_key, &[("name", key)]));
        let mut tags = vec![(
            w.all_tags.clone(),
            None,
            f.tag.is_none() && missing.is_none(),
        )];
        for key in m.tags.keys() {
            tags.push((
                key.clone(),
                Some((key.clone(), None)),
                f.tag.as_ref().is_some_and(|(k, _)| k == key),
            ));
        }
        let button = |id: &'static str, label: &String, icon: IconName, help: &String| {
            Button::new(id)
                .small()
                .h_8()
                .icon(Icon::new(icon))
                .label(label.clone())
                .tooltip(help.clone())
                .accessibility_label(format!("{help} · {label}"))
        };
        let sorts = [
            (Sort::Name, &w.sort_name),
            (Sort::Type, &w.sort_type),
            (Sort::Location, &w.sort_location),
            (Sort::Issues, &w.sort_findings),
        ];
        let selected = sorts
            .iter()
            .find(|(key, _)| *key == f.sort)
            .map_or(&w.sort_name, |(_, label)| *label);
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(rems(10.))
                    .max_w(rems(22.))
                    .child(search("local-search", &self.local, &w.resource_search)),
            )
            .child(picker(
                button(
                    "type",
                    f.kind.as_ref().unwrap_or(&w.all_types),
                    IconName::Layers,
                    &w.type_filter_aria,
                ),
                kinds,
                cx.processor(|s, value, _, cx| {
                    s.model.filters.kind = value;
                    s.refresh(cx)
                }),
            ))
            .child(picker(
                button(
                    "location",
                    f.location.as_ref().unwrap_or(&w.all_locations),
                    IconName::MapPin,
                    &w.location_filter_aria,
                ),
                locations,
                cx.processor(|s, value, _, cx| {
                    s.model.filters.location = value;
                    s.refresh(cx)
                }),
            ))
            .child(picker(
                button(
                    "tag",
                    f.tag
                        .as_ref()
                        .map_or(missing.as_ref().unwrap_or(&w.all_tags), |(k, _)| k),
                    IconName::Tag,
                    &w.tag_filter_aria,
                ),
                tags,
                cx.processor(|s, value, _, cx| {
                    s.model.filters.missing_key = None;
                    s.model.filters.tag = value;
                    s.refresh(cx)
                }),
            ))
            .when_some(f.tag.as_ref(), |bar, (key, value)| {
                let values = choices(&w.any_value, &m.tags[key], value);
                bar.child(picker(
                    button(
                        "tag-value",
                        value.as_ref().unwrap_or(&w.any_value),
                        IconName::Tags,
                        &w.tag_value_aria,
                    ),
                    values,
                    cx.processor(|s, v, _, cx| {
                        if let Some((_, value)) = &mut s.model.filters.tag {
                            *value = v
                        }
                        s.refresh(cx)
                    }),
                ))
            })
            .child(picker(
                button(
                    "sort",
                    selected,
                    if f.descending {
                        IconName::ArrowDown
                    } else {
                        IconName::ArrowUp
                    },
                    &w.sort_aria,
                ),
                sorts
                    .into_iter()
                    .map(|(key, name)| (name.clone(), key, key == f.sort))
                    .collect(),
                cx.processor(|s, key, _, cx| s.sort_by(key, cx)),
            ))
    }
    fn sort_by(&mut self, sort: Sort, cx: &mut Context<Self>) {
        let f = &mut self.model.filters;
        f.descending = if f.sort == sort {
            !f.descending
        } else {
            sort == Sort::Issues
        };
        f.sort = sort;
        self.refresh(cx);
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let narrow = window.viewport_size().width < window.rem_size() * 72.;
        let inspector = self.model.selection.active.is_some() || self.breakdown;
        let nav = self.nav && !(narrow && self.model.selection.active.is_some());
        h_flex()
            .items_stretch()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(nav, |root| root.child(self.sidebar(narrow, cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(self.header(narrow && nav && inspector, cx))
                    .child(self.table(narrow && nav && inspector, cx)),
            )
            .when(inspector, |root| {
                root.child(reveal(
                    (
                        "inspector",
                        usize::from(self.model.selection.active.is_some()),
                    ),
                    self.inspector(narrow, cx),
                ))
            })
            .bg(p.canvas)
    }
}

#[cfg(test)]
mod tests;
