use super::*;
use gpui_kit::component::Disableable;
use std::collections::VecDeque;

// Each window owns its trail. Keep only UI state, never a database handle,
// credentials or a copy of a potentially large graph.
#[derive(Default)]
pub(super) struct History {
    back: VecDeque<Visit>,
    forward: VecDeque<Visit>,
}

struct Visit {
    route: Route,
    state: State,
}

enum State {
    Estate(Box<explorer::ExplorerHistory>, Box<maps::Location>),
    Map(Box<maps::Location>),
    Queries(Box<queries::QueryHistory>),
    Review(Box<review::ReviewState>),
    Retained,
}

impl Shell {
    pub(super) fn can_close(&self, cx: &mut App) -> bool {
        !self
            .workspace
            .as_ref()
            .is_some_and(|w| w.tools.clone().update(cx, |t, cx| t.blocks_close(cx)))
    }

    pub(super) fn new_window(
        &self,
        snapshot: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.open_window_at(snapshot, None, window, cx)
    }

    pub(super) fn open_window_at(
        &self,
        snapshot: Option<String>,
        resource: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let source = self
            .workspace
            .as_ref()
            .map(|ws| Source {
                path: ws.estate.path.clone(),
                snapshot: snapshot.or_else(|| Some(ws.estate.snapshot().id.clone())),
            })
            .unwrap_or_default();
        let mut bounds = window.bounds();
        bounds.origin += point(px(24.), px(24.));
        if let Some(display) = window.display(cx) {
            let visible = display.visible_bounds();
            if bounds.right() > visible.right() {
                bounds.origin.x = visible.origin.x;
            }
            if bounds.bottom() > visible.bottom() {
                bounds.origin.y = visible.origin.y;
            }
        }
        let owner = cx.weak_entity();
        let route = self.route;
        // Opening a second native window can synchronously dispatch focus
        // events to the first. Finish the current update before opening it.
        cx.defer(move |cx| {
            let opened = crate::open_workspace(source, bounds, cx);
            cx.spawn(async move |cx| match opened.await {
                Ok((_, shell)) => shell.update(cx, |s, _| {
                    s.route = if resource.is_some() {
                        Route::Estate
                    } else {
                        route
                    };
                    s.initial_resource = resource;
                }),
                Err(err) => {
                    let _ = owner.update(cx, |s, cx| {
                        s.error = Some(err.to_string());
                        cx.notify();
                    });
                }
            })
            .detach();
        });
    }

    fn current(&self, cx: &App) -> Visit {
        let state = match (&self.workspace, self.route) {
            (Some(ws), Route::Estate | Route::Explore) => State::Estate(
                Box::new(ws.explorer.read(cx).history(cx)),
                Box::new(ws.maps.read(cx).location(cx)),
            ),
            (Some(ws), Route::Queries) => State::Queries(Box::new(ws.queries.read(cx).history(cx))),
            (Some(ws), Route::Overview | Route::Regions) => {
                State::Map(Box::new(ws.maps.read(cx).location(cx)))
            }
            (Some(ws), route) => match route.review() {
                Some(ix) => State::Review(Box::new(ws.reviews[ix].read(cx).review_state(cx))),
                None => State::Retained,
            },
            _ => State::Retained,
        };
        Visit {
            route: self.route,
            state,
        }
    }

    pub(super) fn previous(&self) -> Option<Route> {
        self.history.back.back().map(|v| v.route)
    }

    pub(super) fn leave_settings(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.previous().is_some() {
            self.travel(NavigationDirection::Back, 1, win, cx);
        } else {
            self.show(Route::Overview, win, cx);
        }
    }
    pub(super) fn change_route(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route == route {
            return;
        }
        self.remember(cx);
        if let Some(ws) = self
            .workspace
            .as_ref()
            .filter(|_| self.route == Route::Explore)
        {
            ws.maps.update(cx, |m, _| m.leave_focus());
        }
        self.route = route;
        self.last[route.place() as usize] = route;
    }
    pub(super) fn remember(&mut self, cx: &mut Context<Self>) {
        if let Some(ws) = &self.workspace {
            // A table keypress and view switch can occur in one event batch,
            // before the ordinary inventory observer has run.
            if self.route == Route::Estate {
                ws.maps.update(cx, |m, cx| m.sync_inventory(cx));
            }
            self.push_visit(self.current(cx), cx);
        }
    }
    pub(super) fn record_map_visit(
        &mut self,
        explorer: explorer::ExplorerHistory,
        location: maps::Location,
        cx: &mut Context<Self>,
    ) {
        self.push_visit(
            Visit {
                route: Route::Explore,
                state: State::Estate(Box::new(explorer), Box::new(location)),
            },
            cx,
        );
    }
    fn push_visit(&mut self, visit: Visit, cx: &mut Context<Self>) {
        if self.history.back.len() >= 40 {
            self.history.back.pop_front();
        }
        self.history.back.push_back(visit);
        self.history.forward.clear();
        cx.notify();
    }

    pub(super) fn travel(
        &mut self,
        direction: NavigationDirection,
        steps: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.finding {
            self.finding = false;
            self.focus.focus(window, cx);
            cx.notify();
            return;
        }
        let back = direction == NavigationDirection::Back;
        let len = if back {
            self.history.back.len()
        } else {
            self.history.forward.len()
        };
        if steps == 0 || steps > len {
            return;
        }
        let mut target = self.current(cx);
        let History {
            back: past,
            forward: future,
        } = &mut self.history;
        let (from, to) = if back { (past, future) } else { (future, past) };
        for _ in 0..steps {
            if let Some(next) = from.pop_back() {
                to.push_back(target);
                target = next;
            }
        }
        self.route = target.route;
        self.activate(window, cx);
        if let Some(ws) = &self.workspace {
            match target.state {
                State::Estate(state, map) => {
                    ws.explorer
                        .update(cx, |v, cx| v.restore(*state, window, cx));
                    ws.maps.update(cx, |v, cx| v.restore(*map, window, cx));
                }
                State::Queries(state) => {
                    ws.queries.update(cx, |q, cx| q.restore(*state, window, cx))
                }
                State::Map(state) => ws.maps.update(cx, |v, cx| v.restore(*state, window, cx)),
                State::Review(state) => {
                    if let Some(ix) = self.route.review() {
                        ws.reviews[ix].update(cx, |r, cx| {
                            r.restore(*state, window, cx);
                            r.focus_results(window, cx);
                        })
                    }
                }
                State::Retained => {}
            }
        }
    }

    pub(super) fn history_buttons(&self, cx: &Context<Self>) -> Div {
        let labels = &words(cx).gpui;
        let button = |id, icon, label: &str, direction, stack: &VecDeque<Visit>| {
            let hint = stack.back().map_or_else(
                || label.to_owned(),
                |visit| format!("{} · {}", label, visit.route.title(cx)),
            );
            bar_button(id, icon)
                .tooltip(hint)
                .accessibility_label(label.to_owned())
                .disabled(stack.is_empty())
                .on_click(cx.listener(move |s, _, win, cx| s.travel(direction, 1, win, cx)))
        };
        let recent = self
            .history
            .back
            .iter()
            .rev()
            .enumerate()
            .map(|(i, v)| (v.route.title(cx), i + 1, false))
            .collect();
        h_flex()
            .flex_none()
            .rounded_full()
            .bg(palette(cx).track)
            .child(button(
                "history-back",
                IconName::ChevronLeft,
                &labels.back,
                NavigationDirection::Back,
                &self.history.back,
            ))
            .child(button(
                "history-forward",
                IconName::ChevronRight,
                &labels.forward,
                NavigationDirection::Forward,
                &self.history.forward,
            ))
            .child(picker(
                Button::new("history-menu")
                    .ghost()
                    .rounded(px(14.))
                    .h(px(28.))
                    .px_2()
                    .child(Icon::new(IconName::Clock).small())
                    .accessibility_label(labels.navigate_menu.clone())
                    .tooltip(labels.navigate_menu.clone())
                    .disabled(self.history.back.is_empty()),
                recent,
                cx.processor(|s, n, win, cx| s.travel(NavigationDirection::Back, n, win, cx)),
            ))
    }
}
