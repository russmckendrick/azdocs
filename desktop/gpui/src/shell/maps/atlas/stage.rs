use super::*;
use gpui_kit::component::tooltip::Tooltip;
use std::time::Duration;

#[derive(Clone, Copy)]
struct View {
    x: f32,
    y: f32,
    k: f32,
}
impl View {
    fn point(self, (x, y): (f32, f32)) -> Point<Pixels> {
        point(px(self.x + x * self.k), px(self.y + y * self.k))
    }
}

impl Maps {
    pub(super) fn atlas_stage(&self, data: &Data, cx: &Context<Self>) -> Div {
        let a = &words(cx).desktop.overview.atlas;
        let p = palette(cx);
        let area = self.atlas.bounds;
        let owner = cx.weak_entity();
        let width = f32::from(area.width);
        let height = f32::from(area.height);
        let k = (width / 760.).min((height - 52.).max(0.) / 492.);
        let view = View {
            x: (width - 760. * k) * 0.5,
            y: (height - 52. - 492. * k) * 0.5,
            k,
        };
        let mut stage = div()
            .relative()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .bg(p.canvas)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, win, cx| {
                        if area != bounds.size {
                            let owner = owner.clone();
                            cx.defer(move |cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.atlas.bounds = bounds.size;
                                    cx.notify()
                                });
                            });
                        }
                        let mut grid = PathBuilder::stroke(px(0.7));
                        let mut y = -width * 0.5;
                        while y < height + width * 0.5 {
                            for sign in [-1., 1.] {
                                grid.move_to(bounds.origin + point(px(0.), px(y)));
                                grid.line_to(
                                    bounds.origin + point(px(width), px(y + sign * width * 0.5)),
                                );
                            }
                            y += 31.;
                        }
                        if let Ok(grid) = grid.build() {
                            win.paint_path(grid, p.grid.opacity(0.44));
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        if data.decks.is_empty() {
            return stage.child(empty(&a.empty, "", cx).size_full());
        }
        if k <= 0. {
            return stage;
        }
        for (i, route) in data.bridges.iter().enumerate() {
            let path = route.map(|pt| view.point(pt));
            stage = stage.child(
                canvas(
                    |_, _, _| (),
                    move |b, _, win, _| {
                        for (weight, color) in [
                            (9., p.accent.opacity(0.14)),
                            (4., p.fill.opacity(0.65)),
                            (1.5, p.ice),
                        ] {
                            let mut line = PathBuilder::stroke(px(weight));
                            line.move_to(b.origin + path[0]);
                            for pt in &path[1..] {
                                line.line_to(b.origin + *pt);
                            }
                            if let Ok(line) = line.build() {
                                win.paint_path(line, color);
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
            if !cx.reduce_motion() {
                stage = stage.child(
                    div()
                        .absolute()
                        .size_3()
                        .rounded_full()
                        .bg(p.ice.opacity(0.3))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(5.)).rounded_full().bg(p.ink))
                        .with_animation(
                            ("atlas-bridge", i),
                            Animation::new(Duration::from_millis(3200)).repeat(),
                            move |v, t| {
                                let f = (t * 3.).min(2.999);
                                let j = f as usize;
                                let pt = path[j] + (path[j + 1] - path[j]) * (f - j as f32);
                                v.left(pt.x - px(6.)).top(pt.y - px(6.))
                            },
                        ),
                );
            }
        }
        for (i, &deck) in data.decks.iter().enumerate() {
            let island = &data.model.islands[i];
            let center = view.point((deck.x, deck.y));
            let extent = deck.extent() * k;
            let active = self.atlas.hover == Some(i);
            let dim = !active && self.atlas.hover.is_some();
            let top = center.y - px(154. * k);
            let mut tile = div()
                .absolute()
                .left(center.x - px(extent * 0.5))
                .top(top)
                .w(px(extent))
                .h(px(312. * k))
                .child(img(data.images[i].clone()).absolute().size_full());
            let first = island.groups[0];
            let owner = self.owner.clone();
            let target = self.atlas_target(data, first);
            let hot = div()
                .id(("island-map", i))
                .test_support()
                .absolute()
                .left(px(extent * 0.08))
                .w(px(extent * 0.84))
                .top(px(51. * k))
                .h(px((109. + deck.width as f32 * 0.48) * k))
                .on_hover(cx.listener(move |s, hover: &bool, _, cx| s.focus_island(i, *hover, cx)))
                .when(island.groups.len() == 1, |v| {
                    v.cursor_pointer()
                        .on_click(move |_, win, cx| target.open(&owner, win, cx))
                });
            tile = tile.child(hot);
            let n = island.blocks.len();
            let unit = deck.scale(n) * k;
            for (j, ((x, y, h), block)) in deck.lots(n).zip(&island.blocks).enumerate() {
                let size = (unit * if self.atlas.layer == 0 { 29. } else { 26. }).clamp(13., 46.);
                let left = extent * 0.5 + x as f32 * unit - size / 2.;
                let y = 154. * k + (y - h - 6) as f32 * unit - size / 2.;
                tile = tile.child(
                    div()
                        .size(px(size))
                        .child(self.roof(data, block, i * 10 + j, size, cx))
                        .absolute()
                        .left(px(left))
                        .top(px(y)),
                );
            }
            let id = self.atlas.layer * 16 + i * 4 + usize::from(active) + 2 * usize::from(dim);
            let reduced = cx.reduce_motion();
            stage = stage.child(tile.with_animation(
                ("atlas-tile", id),
                motion(190),
                move |v, t| {
                    let t = if reduced { 1. } else { t };
                    let lift = if active && !reduced { 5. * t } else { 0. };
                    v.top(top - px(lift))
                        .opacity(if dim { 1. - 0.19 * t } else { 0.81 + 0.19 * t })
                },
            ));
            let mut label = v_flex()
                .w_full()
                .gap_1()
                .child(self.island_label(data, i, cx));
            match self.atlas.layer {
                1 => {
                    let mut levels = [0; 4];
                    for b in &island.blocks {
                        for (total, n) in levels.iter_mut().zip(b.coverage.severity) {
                            *total += n;
                        }
                    }
                    label = label.child(sidebar::severity_bar(levels, p));
                }
                2 => {
                    let n = island.tag_count(self.atlas.key.as_deref());
                    label =
                        label.child(sidebar::tag_bar(n, island.resources, ("atlas-tags", i), cx));
                }
                _ => {}
            }
            let label_w = (extent * 0.95).clamp(149., 246.).min(width * 0.42);
            let y = center.y + px((deck.width as f32 * 0.5 + 23.) * k);
            stage = stage.child(
                div()
                    .absolute()
                    .left(center.x - px(label_w * 0.5))
                    .top(y)
                    .w(px(label_w))
                    .id(("island-label", i))
                    .on_hover(cx.listener(move |s, h: &bool, _, cx| s.focus_island(i, *h, cx)))
                    .child(label),
            );
        }
        let w = words(cx);
        let hint = if data.resources
            > data
                .model
                .islands
                .iter()
                .map(|i| i.blocks.len())
                .sum::<usize>()
        {
            a.blocks.clone()
        } else if self.atlas.layer == 2 {
            self.atlas.key.as_ref().map_or_else(
                || w.gpui.atlas_key_hint.clone(),
                |key| fill(&w.gpui.atlas_missing_key, &[("name", key)]),
            )
        } else {
            w.gpui.atlas_inspect.clone()
        };
        stage.child(
            h_flex()
                .absolute()
                .bottom_2()
                .w_full()
                .justify_center()
                .child(
                    h_flex()
                        .px_3()
                        .py_1()
                        .gap_2()
                        .border_1()
                        .rounded_full()
                        .border_color(p.border)
                        .bg(p.panel)
                        .text_xs()
                        .text_color(p.secondary)
                        .child(
                            Icon::new(if self.atlas.layer == 2 {
                                IconName::Tags
                            } else {
                                IconName::MousePointer2
                            })
                            .small(),
                        )
                        .child(div().max_w(rems(28.)).truncate().child(hint)),
                ),
        )
    }

    pub(super) fn roof(
        &self,
        data: &Data,
        block: &Block,
        id: usize,
        size: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let a = &d.overview.atlas;
        let row = block.row.map(|i| &self.estate.rows[i]);
        let mut title = row.map_or_else(
            || fill(a.resources.pick(block.count), &[("count", &block.count)]),
            |r| format!("{} · {} · {}", r.resource.name, r.kind, r.location),
        );
        let representative = block.representative.map(|ix| &self.estate.rows[ix]);
        if let Some(r) = representative
            && block.count > 1
        {
            title = format!("{} · {title}", r.kind);
        }
        let icon = row.or(representative).map_or(&data.group_icon, |r| {
            &self.browser.icons[&r.resource.azure_type]
        });
        let spatial = data.districts.is_some();
        let mut roof = div()
            .id(("atlas-service", id))
            .test_support()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(
                !spatial
                    || data
                        .districts
                        .as_ref()
                        .is_some_and(|scene| scene.artwork(id)),
                |v| {
                    v.bg(p.ink)
                        .shadow_sm()
                        .border_1()
                        .border_color(p.ice)
                        .hover(|v| v.border_color(p.fill).shadow_md())
                        .child(
                            img(icon.clone())
                                .size(px(size * 0.75))
                                .object_fit(ObjectFit::Contain),
                        )
                },
            )
            .when(spatial, |v| {
                v.on_hover(cx.listener(move |s, active: &bool, _, cx| {
                    s.atlas.camera.highlight(id, *active);
                    cx.notify()
                }))
            });
        let signal = match self.atlas.layer {
            1 => block.severity.map(|level| {
                title.push_str(&format!(
                    " · {}",
                    w.common.severity.get(level.as_str()).label
                ));
                (tone(level, p), IconName::TriangleAlert)
            }),
            2 => {
                let key = self.atlas.key.as_deref();
                let n = block.coverage.count(key);
                let present = n == block.count;
                let description = if let Some(key) = key {
                    if block.count > 1 {
                        format!("{key} · {n}/{}", block.count)
                    } else if let Some(value) = row.and_then(|r| r.resource.tags.as_ref()?.get(key))
                    {
                        format!(
                            "{key} · {}",
                            azdocs::model::rows::cell_to_string(Some(value))
                        )
                    } else {
                        fill(
                            if present {
                                &w.gpui.atlas_has_key
                            } else {
                                &w.gpui.atlas_missing_key
                            },
                            &[("name", &key)],
                        )
                    }
                } else {
                    fill(&a.tagged, &[("tagged", &n), ("total", &block.count)])
                };
                title.push_str(&format!(" · {description}"));
                Some(if present {
                    (p.success, IconName::Check)
                } else {
                    (p.warning, IconName::X)
                })
            }
            _ => None,
        };
        if let Some((color, icon)) = signal {
            let diameter = (size * 0.51).clamp(11., 20.);
            roof = roof
                .when(!spatial, |v| v.border_2().border_color(color))
                .child(
                    div()
                        .absolute()
                        .top(px(-diameter * 0.78 - 2.))
                        .left(px(size * 0.76 - diameter * 0.5 - 2.))
                        .size(px(diameter))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(color)
                        .border_1()
                        .border_color(p.panel)
                        .child(
                            Icon::new(icon)
                                .with_size(px(diameter * 0.78))
                                .text_color(p.panel),
                        ),
                );
        } else if self.atlas.layer == 1 {
            roof = roof.opacity(0.64)
        }
        if let Some(row) = row {
            let owner = self.owner.clone();
            let resource = row.resource.id.clone();
            let map = cx.weak_entity();
            roof = roof
                .role(Role::Button)
                .cursor_pointer()
                .on_click(move |_, win, cx| {
                    cx.stop_propagation();
                    if spatial
                        && map
                            .upgrade()
                            .is_some_and(|m| m.read(cx).atlas.camera.dragged())
                    {
                        return;
                    }
                    let _ = owner.update(cx, |s, cx| s.open_resource(&resource, win, cx));
                });
        } else {
            if spatial
                && let Some(r) = representative
                && let [ix] = data.model.islands[id / 10].groups.as_slice()
            {
                let owner = self.owner.clone();
                let map = cx.weak_entity();
                let mut target = self.atlas_target(data, *ix);
                target.kind = Some(r.kind.clone());
                if (target.layer == 1 && block.severity.is_none())
                    || (target.layer == 2
                        && block.coverage.count(self.atlas.key.as_deref()) == block.count)
                {
                    target.layer = 0;
                    target.key = None;
                }
                roof = roof
                    .role(Role::Button)
                    .cursor_pointer()
                    .on_click(move |_, win, cx| {
                        cx.stop_propagation();
                        if !map
                            .upgrade()
                            .is_some_and(|m| m.read(cx).atlas.camera.dragged())
                        {
                            target.open(&owner, win, cx)
                        }
                    });
            }
            roof = roof.child(
                div()
                    .absolute()
                    .bottom(px(-8.))
                    .rounded_md()
                    .px_1()
                    .bg(p.navy)
                    .text_color(p.ink)
                    .text_xs()
                    .child(format!("×{}", block.count)),
            );
        }
        roof.aria_label(title.clone())
            .tooltip(move |win, cx| Tooltip::new(title.clone()).build(win, cx))
    }

    pub(super) fn island_label(&self, data: &Data, i: usize, cx: &Context<Self>) -> AnyElement {
        let w = words(cx);
        let a = &w.desktop.overview.atlas;
        let p = palette(cx);
        let island = &data.model.islands[i];
        let first = island.groups[0];
        let g = &self.estate.groups[first];
        let title = if data.model.mode == "subscription" {
            self.estate
                .subscriptions
                .iter()
                .find(|s| s.id == g.subscription)
                .map_or(&g.subscription, |s| &s.name)
        } else {
            match island.risk.as_deref() {
                Some("high") => &a.high,
                Some("other") => &a.other,
                Some("none") => &a.none,
                _ => &g.name,
            }
        };
        let metric = match self.atlas.layer {
            1 => fill(
                a.findings.pick(island.findings),
                &[("count", &island.findings)],
            ),
            2 => {
                let n = island.tag_count(self.atlas.key.as_deref());
                if let Some(key) = &self.atlas.key {
                    format!("{key} · {n}/{}", island.resources)
                } else {
                    fill(&a.tagged, &[("tagged", &n), ("total", &island.resources)])
                }
            }
            _ => fill(
                a.resources.pick(island.resources),
                &[("count", &island.resources)],
            ),
        };
        let button = choice(("island", i), self.atlas.hover == Some(i), cx)
            .h_auto()
            .w_full()
            .px_2()
            .py_1()
            .border_1()
            .border_color(p.border)
            .accessibility_label(title.clone())
            .tooltip(format!("{title} · {metric}"))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.clone()),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(metric),
            );
        let owner = self.owner.clone();
        if island.groups.len() == 1 {
            let target = self.atlas_target(data, first);
            button
                .on_click(move |_, win, cx| target.open(&owner, win, cx))
                .into_any_element()
        } else {
            let items = island
                .groups
                .iter()
                .map(|&ix| {
                    let g = &self.estate.groups[ix];
                    (
                        format!("{} · {}", g.name, g.subscription),
                        self.atlas_target(data, ix),
                        false,
                    )
                })
                .collect();
            picker(button, items, move |t, win, cx| t.open(&owner, win, cx)).into_any_element()
        }
    }
}
