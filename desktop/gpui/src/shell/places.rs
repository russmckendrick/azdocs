//! Five places, each with a few views. The sidebar lists the places; the middle
//! of the toolbar holds the views of the open one.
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
                Route::Collected,
                Route::Websites,
                Route::Collect,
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
            Self::Timeline | Self::Collected | Self::Queries | Self::Collect | Self::Websites => {
                Place::Snapshots
            }
            Self::Settings => Place::Settings,
        }
    }

    /// The view it is a part of. The rows of one query are a page of the list of
    /// queries, which is where they are opened from.
    pub(super) fn view(self) -> Self {
        match self {
            Self::Queries => Self::Collected,
            _ => self,
        }
    }

    pub(super) fn id(self) -> &'static str {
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
            Self::Collected => "collected",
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
            Self::Collected => (&w.gpui.timeline_page.collected, IconName::Database),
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
        let at = views
            .iter()
            .position(|r| *r == self.route.view())
            .unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(views.len() as isize) as usize;
        self.workspace_route(views[next], win, cx);
    }

    /// The height of the toolbar, and of the strip beside it that the window's
    /// own buttons sit in on macOS.
    pub(super) const BAR: Pixels = px(52.);

    /// Folded on macOS it is still wide enough to hold all three window
    /// controls, with the same margin after them as before them.
    pub(super) fn side(compact: bool) -> Pixels {
        match (compact, cfg!(target_os = "macos")) {
            (false, _) => px(212.),
            (true, true) => px(99.),
            (true, false) => px(64.),
        }
    }

    /// Glass bends light along its own edge. That edge goes past the window on
    /// three sides and under the content on the fourth, so the sidebar is one
    /// plain sheet from top to bottom.
    pub(super) fn pane(&self, window: &Window) -> Bounds<Pixels> {
        const PAST: Pixels = px(40.);
        Bounds::new(
            point(-PAST, -PAST),
            size(
                Self::side(self.compact(window)) + PAST * 2.,
                window.viewport_size().height + PAST * 2.,
            ),
        )
    }

    pub(super) fn compact(&self, window: &Window) -> bool {
        !self.sidebar_open || window.viewport_size().width < px(820.)
    }

    /// Shows or hides the names. It stays beside the window's buttons while
    /// there is room, and moves to the toolbar when there is not.
    pub(super) fn fold_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let nav = &words(cx).desktop.nav;
        let hint = if self.sidebar_open {
            &nav.unpin
        } else {
            &nav.pin
        };
        bar_button("sidebar-minimise", IconName::PanelLeft)
            .tooltip(hint.clone())
            .on_click(cx.listener(|s, _, _, cx| {
                s.sidebar_open ^= true;
                cx.notify();
            }))
    }

    pub(super) fn sidebar(&self, compact: bool, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let nav = &words(cx).desktop.nav;
        let high = self.workspace.as_ref().map_or(0, |ws| {
            ws.estate
                .findings
                .iter()
                .filter(|f| f.severity == azdocs::model::Severity::High)
                .count()
        });
        let place = |place: Place| {
            let (name, icon) = place.item(cx);
            let active = self.route.place() == place;
            let alerts = place == Place::Review && high > 0;
            let mut hint = format!("{name} · {}", place.shortcut(win, cx));
            if alerts {
                hint = format!(
                    "{hint} · {}",
                    azdocs::labels::fill(&nav.high_findings_badge, &[("count", &high)])
                );
            }
            let update = place == Place::Settings && Updates::shared(cx).read(cx).phase.waiting();
            if update {
                hint = format!("{hint} · {}", words(cx).gpui.updates.waiting);
            }
            let icon = Icon::new(icon).size(px(17.)).text_color(p.sidebar_icon);
            let button = plain(place.id())
                .bg(if active {
                    p.selected
                } else {
                    transparent_black()
                })
                .w_full()
                .h(px(30.))
                .rounded(px(8.))
                .toggled(active)
                .tooltip(hint.clone())
                .accessibility_label(if update { hint } else { name.to_owned() })
                .on_click(cx.listener(move |s, _, win, cx| s.open_place(place, win, cx)));
            if compact {
                return button.w(px(44.)).self_center().px_0().child(
                    div().relative().child(icon).when(alerts || update, |v| {
                        let tone = if alerts { p.danger } else { p.accent };
                        v.child(dot(tone).absolute().top(px(-3.)).right(px(-5.)))
                    }),
                );
            }
            button.px(px(9.)).child(
                h_flex()
                    .w_full()
                    .gap(px(9.))
                    .child(icon)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(name.to_owned()),
                    )
                    .when(update, |v| v.child(dot(p.accent)))
                    .when(alerts, |v| {
                        v.child(
                            div()
                                .text_color(if active { p.text } else { p.sidebar_muted })
                                .child(high.to_string()),
                        )
                    }),
            )
        };
        // Without the view, a window made for glass has nothing behind it.
        let bare = self.glass.is_none()
            && crate::theme::material() == WindowBackgroundAppearance::Transparent;
        v_flex()
            .w(Self::side(compact))
            .flex_none()
            .h_full()
            .min_h_0()
            .bg(if bare {
                p.sidebar_plain
            } else {
                crate::theme::sidebar_tint(cx)
            })
            .border_r(HAIR)
            .border_color(p.line)
            .px(px(10.))
            .pb(px(10.))
            .child(
                h_flex()
                    .flex_none()
                    .h(Self::BAR)
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .when(!compact, |v| v.child(self.fold_button(cx))),
            )
            .when(self.workspace.is_some(), |v| {
                v.child(
                    v_flex()
                        .gap(px(2.))
                        .children(
                            Place::ALL
                                .into_iter()
                                .filter(|v| *v != Place::Settings)
                                .map(&place),
                        )
                        .child(div().h(px(12.)))
                        .child(place(Place::Settings)),
                )
            })
            .child(div().flex_1())
            .when_some(self.workspace.as_ref(), |v, ws| {
                v.child(self.source_menu(ws, compact, cx))
            })
    }

    /// The views of the open place.
    pub(super) fn views(&self, ws: &Workspace, tight: bool, cx: &Context<Self>) -> Option<Div> {
        let views = self.route.place().views();
        if views.len() == 1 {
            return None;
        }
        let p = palette(cx);
        let e = &ws.estate;
        let changes = ws.reviews[2]
            .read(cx)
            .change_total(ws.maps.read(cx).initial_change_total(), cx);
        Some(segments(cx).children(views.iter().map(|&route| {
            let name = route.item(cx).0;
            let total = match route {
                Route::Estate => Some(e.rows.len()),
                Route::Findings => Some(e.findings.len()),
                Route::Changes => changes,
                _ => None,
            };
            segment(route.id(), self.route.view() == route, cx)
                .when(tight, |b| {
                    // Four names only just fit in the smallest window.
                    let side = if views.len() > 3 { 5. } else { 8. };
                    b.px(px(side)).text_size(rems(0.8))
                })
                .accessibility_label(name.to_owned())
                .child(h_flex().gap_1p5().child(name.to_owned()).when_some(
                    total.filter(|n| *n > 0),
                    |v, n| {
                        v.child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::NORMAL)
                                .text_color(p.secondary)
                                .child(n.to_string()),
                        )
                    },
                ))
                .on_click(cx.listener(move |s, _, win, cx| s.workspace_route(route, win, cx)))
        })))
    }

    /// The panel that belongs to the open view, if it has one.
    pub(super) fn tree_button(&self, ws: &Workspace, cx: &Context<Self>) -> Option<Button> {
        if self.route.workspace() != Route::Estate {
            return None;
        }
        let label = &words(cx).gpui.show_tree;
        let open = ws.maps.read(cx).tree_open();
        Some(
            bar_button("toggle-tree", IconName::ListTree)
                .toggled(open)
                .when(open, |b| b.bg(palette(cx).selected))
                .accessibility_label(label.clone())
                .tooltip(label.clone())
                .on_click(cx.listener(|s, _, _, cx| {
                    if let Some(ws) = &s.workspace {
                        ws.maps.update(cx, |m, cx| m.toggle_sidebar(cx));
                    }
                })),
        )
    }
}
