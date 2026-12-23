//! Five places, each with a few views. The sidebar lists the places; the bar
//! above a workspace lists the views of the open one.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    Overview,
    Estate,
    Review,
    Publish,
    Snapshots,
    Settings,
}

impl Place {
    pub(super) const ALL: [Self; 6] = [
        Self::Overview,
        Self::Estate,
        Self::Review,
        Self::Publish,
        Self::Snapshots,
        Self::Settings,
    ];

    /// The first view is where a place opens until another one has been used.
    pub(super) fn views(self) -> &'static [Route] {
        match self {
            Self::Overview => &[Route::Overview],
            Self::Estate => &[Route::Estate, Route::Explore, Route::Regions],
            Self::Review => &[Route::Findings, Route::Governance, Route::Changes],
            Self::Publish => &[Route::Exports, Route::Iac],
            Self::Snapshots => &[
                Route::Timeline,
                Route::Collect,
                Route::Queries,
                Route::Websites,
            ],
            Self::Settings => &[Route::Settings],
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Overview => "place-overview",
            Self::Estate => "place-estate",
            Self::Review => "place-review",
            Self::Publish => "place-publish",
            Self::Snapshots => "place-snapshots",
            Self::Settings => "settings",
        }
    }

    pub(super) fn item(self, cx: &App) -> (&str, IconName) {
        let w = words(cx);
        let n = &w.desktop.nav;
        match self {
            Self::Overview => (&n.overview, IconName::LayoutDashboard),
            Self::Estate => (&n.estate, IconName::Layers),
            Self::Review => (&n.review, IconName::TriangleAlert),
            Self::Publish => (&w.gpui.publish, IconName::Download),
            Self::Snapshots => (&w.gpui.snapshots, IconName::Clock),
            Self::Settings => (&n.settings, IconName::Settings),
        }
    }

    pub(super) fn shortcut(self, win: &Window, cx: &App) -> String {
        let action: &dyn Action = match self {
            Self::Overview => &ShowOverview,
            Self::Estate => &ShowEstate,
            Self::Review => &ShowReview,
            Self::Publish => &ShowPublish,
            Self::Snapshots => &ShowSnapshots,
            Self::Settings => &ShowSettings,
        };
        win.keystroke_text_for(action, cx)
    }
}

impl Route {
    pub(super) fn place(self) -> Place {
        match self {
            Self::Overview => Place::Overview,
            Self::Estate | Self::Explore | Self::Regions => Place::Estate,
            Self::Findings | Self::Governance | Self::Changes => Place::Review,
            Self::Exports | Self::Iac => Place::Publish,
            Self::Timeline | Self::Collect | Self::Queries | Self::Websites => Place::Snapshots,
            Self::Settings => Place::Settings,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Estate => "estate-inventory",
            Self::Explore => "estate-split",
            Self::Regions => "regions",
            Self::Findings => "findings",
            Self::Governance => "governance",
            Self::Changes => "history",
            Self::Exports => "exports",
            Self::Iac => "iac",
            Self::Timeline => "timeline",
            Self::Collect => "collect",
            Self::Queries => "queries",
            Self::Websites => "websites",
            Self::Settings => "settings-view",
        }
    }

    pub(super) fn item(self, cx: &App) -> (&str, IconName) {
        let w = words(cx);
        let n = &w.desktop.nav;
        match self {
            Self::Overview => (&n.overview, IconName::LayoutDashboard),
            Self::Estate => (&w.gpui.list, IconName::Layers),
            Self::Explore => (&w.gpui.estate_split, IconName::Network),
            Self::Regions => (&n.regions, IconName::Globe),
            Self::Findings => (&n.findings, IconName::TriangleAlert),
            Self::Governance => (&w.gpui.tags_view, IconName::Tags),
            Self::Changes => (&n.history, IconName::ArrowLeftRight),
            Self::Exports => (&w.gpui.reports_view, IconName::File),
            Self::Iac => (&w.gpui.export_iac_title, IconName::Terminal),
            Self::Timeline => (&w.gpui.timeline, IconName::Clock),
            Self::Collect => (&w.desktop.shell.collect, IconName::RefreshCw),
            Self::Queries => (&w.gpui.collected_data, IconName::Database),
            Self::Websites => (&w.common.websites.title, IconName::Monitor),
            Self::Settings => (&n.settings, IconName::Settings),
        }
    }

    /// The name on its own, for lists that mix the views of several places.
    pub(super) fn title(self, cx: &App) -> String {
        let place = self.place();
        let name = self.item(cx).0;
        if place.views().len() == 1 {
            name.to_owned()
        } else {
            format!("{} · {name}", place.item(cx).0)
        }
    }
}

impl Shell {
    pub(super) fn open_place(&mut self, place: Place, win: &mut Window, cx: &mut Context<Self>) {
        self.workspace_route(self.last[place as usize], win, cx);
    }

    pub(super) fn step_view(&mut self, delta: isize, win: &mut Window, cx: &mut Context<Self>) {
        let views = self.route.place().views();
        let at = views.iter().position(|r| *r == self.route).unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(views.len() as isize) as usize;
        self.workspace_route(views[next], win, cx);
    }

    pub(super) fn sidebar(
        &self,
        ws: &Workspace,
        compact: bool,
        win: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let p = palette(cx);
        let nav = &words(cx).desktop.nav;
        let high = ws
            .estate
            .findings
            .iter()
            .filter(|f| f.severity == azdocs::model::Severity::High)
            .count();
        let row = |id: &'static str, icon, name: &str, active: bool, hint: String| {
            let ink = if active { p.ink } else { p.muted };
            let icon = Icon::new(icon).text_color(if active { p.ice } else { p.muted });
            let button = frame_button(id, active, cx)
                .w_full()
                .h_9()
                .toggled(active)
                .tooltip(hint)
                .accessibility_label(name.to_owned());
            if compact {
                return button.px_0().justify_center().icon(icon);
            }
            button.px_2().justify_start().child(
                h_flex()
                    .w_full()
                    .gap_2p5()
                    .child(icon)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(ink)
                            .child(name.to_owned()),
                    )
                    .when(id == Place::Review.id() && high > 0, |v| {
                        v.child(chip(high.to_string(), p.danger))
                    }),
            )
        };
        let place = |place: Place| {
            let (name, icon) = place.item(cx);
            let active = self.route.place() == place;
            let mut hint = format!("{name} · {}", place.shortcut(win, cx));
            if place == Place::Review && high > 0 {
                hint = format!(
                    "{hint} · {}",
                    azdocs::labels::fill(&nav.high_findings_badge, &[("count", &high)])
                );
            }
            row(place.id(), icon, name, active, hint)
                .on_click(cx.listener(move |s, _, win, cx| s.open_place(place, win, cx)))
        };
        let (fold, icon) = if compact {
            (&nav.pin, IconName::PanelLeftOpen)
        } else {
            (&nav.unpin, IconName::PanelLeftClose)
        };
        v_flex()
            .w(if compact { rems(3.25) } else { rems(11.) })
            .flex_none()
            .min_h_0()
            .bg(p.navy)
            .text_color(p.ink)
            .border_r_1()
            .border_color(p.lift)
            .p_2()
            .gap_1()
            .children(
                Place::ALL
                    .into_iter()
                    .filter(|v| *v != Place::Settings)
                    .map(place),
            )
            .child(div().flex_1())
            .child(place(Place::Settings))
            .child(
                row("sidebar-minimise", icon, fold, false, fold.clone()).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.sidebar_open ^= true;
                        cx.notify();
                    },
                )),
            )
    }

    /// The views of the open place, with the one action that belongs to it.
    pub(super) fn views(&self, ws: &Workspace, win: &Window, cx: &Context<Self>) -> Option<Div> {
        let place = self.route.place();
        let views = place.views();
        if views.len() == 1 {
            return None;
        }
        let p = palette(cx);
        let g = &words(cx).gpui;
        let e = &ws.estate;
        let wide = win.viewport_size().width >= win.rem_size() * 66.;
        let changes = ws.reviews[2]
            .read(cx)
            .change_total(ws.maps.read(cx).initial_change_total(), cx);
        let mut bar = h_flex()
            .flex_none()
            .h_11()
            .px_3()
            .gap_1()
            .bg(p.panel)
            .border_b_1()
            .border_color(p.line);
        for &route in views {
            let active = self.route == route;
            let name = route.item(cx).0;
            let total = match route {
                Route::Estate => Some(e.rows.len()),
                Route::Findings => Some(e.findings.len()),
                Route::Changes => changes,
                _ => None,
            };
            bar = bar.child(
                choice(route.id(), active, cx)
                    .toggled(active)
                    .accessibility_label(name.to_owned())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .child(name.to_owned()),
                            )
                            .when_some(total.filter(|n| *n > 0), |v, n| {
                                v.child(
                                    div().text_xs().text_color(p.secondary).child(n.to_string()),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |s, _, win, cx| s.workspace_route(route, win, cx))),
            );
        }
        bar = bar.child(div().flex_1());
        if self.route.workspace() == Route::Estate {
            let open = ws.maps.read(cx).tree_open();
            bar = bar.child(
                choice("toggle-tree", open, cx)
                    .toggled(open)
                    .icon(Icon::new(IconName::PanelLeft))
                    .accessibility_label(g.show_tree.clone())
                    .tooltip(g.show_tree.clone())
                    .when(wide, |b| b.label(g.show_tree.clone()))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(ws) = &s.workspace {
                            ws.maps.update(cx, |m, cx| m.toggle_sidebar(cx));
                        }
                    })),
            );
        }
        Some(bar)
    }
}
