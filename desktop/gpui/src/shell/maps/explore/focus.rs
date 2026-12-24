//! Focus mode: the map alone, with only the chosen thing and what it connects to.
use super::*;

/// How much of everything else can still be seen.
pub(in crate::shell::maps) const DIM: f32 = 0.16;

/// What stays bright, by the index of the node and of the link.
pub(in crate::shell::maps) struct Lit {
    pub nodes: Vec<bool>,
    pub links: Vec<bool>,
}

impl Lit {
    /// `None` when the choice says nothing about the rest of the map.
    pub fn new(scene: &Scene, node: Option<usize>, link: Option<usize>) -> Option<Self> {
        let g = &scene.graph;
        let index: std::collections::HashMap<_, _> = g
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let ends = |l: &TopologyLinkDto| {
            [
                index.get(l.source_id.as_str()).copied(),
                index.get(l.target_id.as_str()).copied(),
            ]
        };
        let mut nodes = vec![false; g.nodes.len()];
        let mut links = vec![false; g.links.len()];
        if let Some(i) = link {
            *links.get_mut(i)? = true;
        } else {
            // Choosing a network or an open group means everything inside it.
            let mut subject = vec![false; g.nodes.len()];
            *subject.get_mut(node?)? = true;
            if let Some(span) = scene.children.get(&node?) {
                subject[span.clone()].fill(true);
            }
            for _ in 0..2 {
                for (i, n) in g.nodes.iter().enumerate() {
                    let parent = n.parent_id.as_deref().and_then(|id| index.get(id));
                    if parent.is_some_and(|&p| subject[p]) {
                        subject[i] = true;
                    }
                }
            }
            for (i, l) in g.links.iter().enumerate() {
                links[i] = ends(l).into_iter().flatten().any(|n| subject[n]);
            }
            nodes = subject;
        }
        for (l, _) in g.links.iter().zip(&links).filter(|(_, lit)| **lit) {
            for n in ends(l).into_iter().flatten() {
                nodes[n] = true;
            }
        }
        // A resource keeps the frames that say where it is.
        for i in 0..nodes.len() {
            if !nodes[i] {
                continue;
            }
            let mut at = i;
            while let Some(&up) = g.nodes[at]
                .parent_id
                .as_deref()
                .and_then(|id| index.get(id))
            {
                nodes[up] = true;
                at = up;
            }
            if let Some((&group, _)) = scene.children.iter().find(|(_, span)| span.contains(&i)) {
                nodes[group] = true;
            }
        }
        Some(Self { nodes, links })
    }
}

impl Maps {
    pub(in crate::shell::maps) fn lit(&self) -> Option<Lit> {
        if !self.browser.focused {
            return None;
        }
        Lit::new(self.scene.as_ref()?, self.active, self.connection)
    }

    pub(in crate::shell) fn focused(&self) -> bool {
        self.route == Route::Explore && self.browser.focused
    }

    pub(in crate::shell) fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        self.browser.focused ^= true;
        self.browser.options = false;
        self.frame_focus();
        // The panels around the map belong to the window, which may be the caller.
        let owner = self.owner.clone();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |_, cx| cx.notify());
        });
        cx.notify();
    }

    pub(in crate::shell) fn leave_focus(&mut self) {
        self.browser.focused = false;
    }

    /// In place of the toolbar: what is in focus, and the way out. The window is
    /// moved by it, and its own buttons sit in it on macOS.
    pub(super) fn focus_bar(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let t = &w.desktop.topology.tools;
        let subject = self.scene.as_ref().and_then(|scene| {
            let g = &scene.graph;
            let i = self.active.filter(|&i| i < g.nodes.len())?;
            let links = Lit::new(scene, Some(i), None)?;
            let n = links.links.iter().filter(|on| **on).count();
            Some((
                g.nodes[i].name.clone(),
                format!("{n} {}", w.desktop.topology.connector.pick(n)),
            ))
        });
        let drag = || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };
        h_flex()
            .flex_none()
            .h(Shell::BAR)
            .px(px(14.))
            .gap_2()
            .bg(p.sheet)
            .border_b(HAIR)
            .border_color(p.line)
            .child(drag())
            .child(match subject {
                Some((name, links)) => h_flex()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(caption(&links, cx).flex_none()),
                None => h_flex().child(caption(&w.gpui.focus_idle, cx)),
            })
            .child(drag())
            .child(self.save_menu(Anchor::TopRight, cx))
            .child(
                plain("leave-focus")
                    .icon(Icon::new(IconName::Minimize).small())
                    .label(t.exit_focus.clone())
                    .on_click(cx.listener(|s, _, _, cx| s.toggle_focus(cx))),
            )
    }

    /// Brings the bright part of the map into view.
    pub(in crate::shell::maps) fn frame_focus(&mut self) {
        let Some((scene, lit)) = self.scene.as_ref().zip(self.lit()) else {
            return;
        };
        let tiles: Vec<_> = scene
            .layout
            .nodes
            .iter()
            .zip(&scene.graph.nodes)
            .zip(&lit.nodes)
            .enumerate()
            // Frames reach far past the few things in them that matter here.
            .filter(|(i, ((_, n), lit))| {
                **lit
                    && (self.active == Some(*i)
                        || !(scene.children.contains_key(i)
                            || matches!(n.kind.as_str(), "vnet" | "subnet")))
            })
            .filter_map(|(_, ((tile, _), _))| *tile)
            .collect();
        if !tiles.is_empty() {
            self.animate(Camera::fit(
                tiles.into_iter(),
                self.view.0,
                (self.view.1 - 62.).max(100.),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Route;
    use crate::shell::tests::open_map;
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[gpui_kit::test]
    fn unit_focus_keeps_only_the_map_and_escape_returns(cx: &mut TestAppContext) {
        let (window, shell) = open_map(cx, 1380.);
        let maps = cx.update(|cx| shell.read(cx).workspace.as_ref().unwrap().maps.clone());
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let ix = maps
                .read(cx)
                .estate
                .rows
                .iter()
                .position(|r| r.resource.name == "vm-app-01")
                .unwrap();
            shell.update(cx, |s, cx| s.show_on_map(ix, win, cx));
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(win.find("find").visible());
            win.click("focus-mode", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(win.find("leave-focus").visible());
            assert!(win.try_find("find").is_none());
            assert!(win.try_find("linked-dock").is_none());
            let m = maps.read(cx);
            let lit = m.lit().unwrap();
            let g = &m.scene.as_ref().unwrap().graph;
            let active = m.active.unwrap();
            for (i, l) in g.links.iter().enumerate() {
                let mine = l.source_id == g.nodes[active].id || l.target_id == g.nodes[active].id;
                assert_eq!(lit.links[i], mine);
            }
            assert!(lit.nodes[active] && lit.nodes.iter().any(|on| !on));
            win.press("escape", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(win.find("find").visible());
            assert!(!maps.read(cx).focused());
            assert!(
                maps.read(cx).active.is_some(),
                "the choice outlives the mode"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_focus_ends_when_another_view_opens(cx: &mut TestAppContext) {
        let (window, shell) = open_map(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("f", cx);
            assert!(shell.read(cx).map_focused(cx));
            crate::shell::tests::go(&shell, Route::Findings, win, cx);
            crate::shell::tests::go(&shell, Route::Explore, win, cx);
            assert!(!shell.read(cx).map_focused(cx));
        })
        .unwrap();
    }
}
