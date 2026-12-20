mod clipboard;
mod history;
mod inspector;
mod model;
mod table;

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
pub(crate) use model::Scope;
use model::{Filters, Model, Signal, Sort};
use std::{collections::HashMap, sync::Arc};

pub(crate) struct LinkedSource {
    pub selected: Option<usize>,
    pub scope: Scope,
    pub filtered: Option<Arc<Vec<usize>>>,
}

impl EventEmitter<crate::record::Jump> for Explorer {}

pub(crate) struct Explorer {
    model: Model,
    search: Entity<InputState>,
    local: Entity<InputState>,
    _local_changes: Subscription,
    table_focus: FocusHandle,
    columns: table::ColumnWidths,
    scroll: UniformListScrollHandle,
    tab: crate::record::Tab,
    breakdown: bool,
    filters_open: bool,
    pages: [usize; 2],
    icons: HashMap<String, Arc<Image>>,
    kind_icons: HashMap<String, Arc<Image>>,
    pub subscription_icon: Arc<Image>,
    group_icon: Arc<Image>,
    all_icon: Arc<Image>,
}

impl Explorer {
    pub fn new(
        estate: Arc<Estate>,
        search: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = words(cx).gpui.filter_rows.clone();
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
            local,
            _local_changes: local_changes,
            table_focus: cx.focus_handle().tab_stop(true),
            columns: table::ColumnWidths::default(),
            scroll: UniformListScrollHandle::new(),
            tab: crate::record::Tab::Details,
            breakdown: false,
            filters_open: false,
            pages: [0; 2],
            icons,
            kind_icons,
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
    pub fn group(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        self.set_scope(Scope::Group(ix), win, cx);
    }
    pub(crate) fn show_types(
        &mut self,
        kind: Option<&str>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model.selection.clear();
        self.reset(win, cx);
        self.model.filters.kind = kind.map(str::to_owned);
        self.filters_open = true;
        self.refresh(cx);
    }
    pub fn show_scope(&mut self, scope: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.set_scope(scope.map_or(Scope::All, Scope::Subscription), w, cx);
    }
    pub fn jump(&mut self, sub: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.set_scope(Scope::Subscription(sub), window, cx);
    }
    fn set_scope(&mut self, scope: Scope, win: &mut Window, cx: &mut Context<Self>) {
        self.model.filters.scope = scope;
        self.model.selection.clear();
        self.clear_linked_filters(win, cx);
    }
    pub fn find(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.local
            .update(cx, |s, cx| s.set_value(query.to_string(), window, cx));
        self.model.filters.local = query.trim().to_lowercase();
        self.refresh(cx);
    }
    #[cfg(test)]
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
    pub fn location(&mut self, location: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.model.selection.clear();
        self.filters_open = true;
        self.model.filters.location = Some(location);
        self.refresh(cx);
    }
    pub(crate) fn linked_source(&self) -> LinkedSource {
        let f = &self.model.filters;
        LinkedSource {
            selected: self.model.selection.active,
            scope: f.scope,
            filtered: f.has_filters().then(|| self.model.results.visible.clone()),
        }
    }
    pub(crate) fn inspect_linked(
        &mut self,
        scope: Scope,
        selected: Option<usize>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model.filters.scope == scope && self.model.selection.active == selected {
            return;
        }
        if self.model.filters.scope != scope {
            self.set_scope(scope, win, cx);
        }
        let Some(ix) = selected else {
            self.close(cx);
            return;
        };

        if self.model.selection.active == Some(ix) {
            return;
        }
        if self.model.results.visible.contains(&ix) {
            self.select(ix, win, cx)
        } else {
            self.open_row(ix, win, cx)
        }
    }
    pub(crate) fn focus_selection(&self, window: &mut Window, cx: &mut App) {
        if self.model.selection.active.is_some() {
            self.table_focus.focus(window, cx);
        }
    }
    pub fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(&ix) = self.model.results.visible.first() {
            self.select(ix, window, cx);
        }
    }
    pub fn open_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = crate::record::Tab::Details;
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
    pub(crate) fn clear_linked_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.filters = Filters {
            scope: self.model.filters.scope,
            ..Filters::default()
        };
        self.local.update(cx, |s, cx| s.set_value("", window, cx));
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.refresh(cx);
    }
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.filters.scope = Scope::All;
        self.clear_linked_filters(window, cx);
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
        let filters = &m.filters;
        let active = [
            filters.kind.is_some(),
            filters.location.is_some(),
            filters.tag.is_some() || filters.missing_key.is_some(),
        ]
        .into_iter()
        .filter(|v| *v)
        .count();
        let buttons = [
            (Signal::All, &w.all, p.accent),
            (Signal::Issues, &w.with_findings, p.warning),
            (Signal::Linked, &w.linked, p.governance),
            (Signal::Untagged, &w.untagged, p.secondary),
        ];
        v_flex()
            .flex_none()
            .gap_2()
            .px_4()
            .py_3()
            .bg(p.panel)
            .child(
                h_flex()
                    .gap_3()
                    .when(!compact, |v| {
                        v.child(img(icon.clone()).size_7().object_fit(ObjectFit::Contain))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .when(m.filters.scope != Scope::All, |v| {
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
                                                .on_click(cx.listener(|s, _, win, cx| {
                                                    s.show_scope(None, win, cx)
                                                })),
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
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(name.clone()),
                            )
                            .child(div().text_xs().text_color(p.secondary).child(summary)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(rems(7.))
                            .max_w(rems(32.))
                            .child(search(
                                "local-search",
                                &self.local,
                                &words(cx).gpui.filter_rows,
                            )),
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
                    .when(m.filters.has_filters(), |row| {
                        row.child(
                            Button::new("clear")
                                .ghost()
                                .small()
                                .accessibility_label(words(cx).gpui.clear_filters.clone())
                                .tooltip(words(cx).gpui.clear_filters.clone())
                                .icon(Icon::new(IconName::X))
                                .when(!compact, |b| b.label(words(cx).gpui.clear_filters.clone()))
                                .on_click(cx.listener(|s, _, window, cx| {
                                    s.clear_linked_filters(window, cx)
                                })),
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
                    .children(buttons.into_iter().map(|(signal, label, color)| {
                        let counts = m.results.counts;
                        count_filter(
                            ("signal", signal as usize),
                            signal == m.filters.signal,
                            label,
                            counts[signal as usize],
                            counts[Signal::All as usize],
                            color,
                            cx,
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.model.filters.signal = signal;
                            s.refresh(cx);
                        }))
                    }))
                    .child(
                        choice("filters", self.filters_open || active > 0, cx)
                            .small()
                            .icon(Icon::new(IconName::Funnel))
                            .toggled(self.filters_open)
                            .tooltip(words(cx).gpui.filters.clone())
                            .accessibility_label(words(cx).gpui.filters.clone())
                            .label(words(cx).gpui.filters.clone())
                            .when(active > 0, |b| b.child(count(active, cx)))
                            .child(
                                Icon::new(if self.filters_open {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                })
                                .small(),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.filters_open = !s.filters_open;
                                cx.notify()
                            })),
                    ),
            )
            .when(self.filters_open, |v| v.child(self.filters(cx)))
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
            .map(|key| fill(&words(cx).gpui.missing_tag_key, &[("name", key)]));
        let mut tags = vec![(
            w.all_tags.clone(),
            None,
            f.tag.is_none() && missing.is_none(),
        )];
        for key in m.tags.keys() {
            tags.push((
                key.clone(),
                Some((key.clone(), true)),
                f.tag.as_ref().is_some_and(|(k, _)| k == key),
            ));
        }
        for key in m.tags.keys() {
            tags.push((
                fill(&words(cx).gpui.missing_tag_key, &[("name", key)]),
                Some((key.clone(), false)),
                f.missing_key.as_ref() == Some(key),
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
                    let filters = &mut s.model.filters;
                    (filters.tag, filters.missing_key) = match value {
                        Some((key, true)) => (Some((key, None)), None),
                        Some((key, false)) => (None, Some(key)),
                        None => (None, None),
                    };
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
        let narrow = window.viewport_size().width < window.rem_size() * 78.;
        let inspector = self.model.selection.active.is_some() || self.breakdown;
        h_flex()
            .items_stretch()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(self.header(narrow && inspector, cx))
                    .child(self.table(narrow && inspector, cx)),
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
