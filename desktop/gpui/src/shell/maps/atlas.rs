//! The same bounded islands and service lots as the desktop Atlas. Only
//! numeric geometry and stylesheet colours enter the SVG, never snapshot text.
use super::*;
use azdocs::labels::fill;
mod districts;
mod drawing;
pub(super) mod intelligence;
mod sidebar;
mod stage;
use crate::components::art;
use crate::theme::Palette;
use azdocs::model::Severity;
use drawing::Deck;
const LEVELS: [Severity; 4] = [
    Severity::High,
    Severity::Medium,
    Severity::Low,
    Severity::Info,
];

fn tone(level: Severity, p: Palette) -> Hsla {
    match level {
        Severity::High => p.danger,
        Severity::Medium => p.warning,
        Severity::Low => p.info,
        Severity::Info => p.secondary,
    }
}
#[derive(Default)]
struct Coverage {
    tagged: usize,
    severity: [usize; 4],
    keys: BTreeMap<String, usize>,
}
impl Coverage {
    fn add(&mut self, row: &crate::data::Row) {
        for f in &row.issues {
            self.severity[f.severity as usize] += 1;
        }
        if row.tagged() {
            self.tagged += 1;
        }
        if let Some(tags) = row
            .resource
            .tags
            .as_ref()
            .and_then(serde_json::Value::as_object)
        {
            for key in tags.keys() {
                *self.keys.entry(key.clone()).or_default() += 1;
            }
        }
    }
    fn count(&self, key: Option<&str>) -> usize {
        key.map_or(self.tagged, |k| self.keys.get(k).copied().unwrap_or(0))
    }
}

#[derive(Deserialize)]
struct Block {
    count: usize,
    severity: Option<Severity>,
    #[serde(skip)]
    row: Option<usize>,
    #[serde(skip)]
    representative: Option<usize>,
    #[serde(skip)]
    coverage: Coverage,
}
#[derive(Deserialize)]
struct Island {
    groups: Vec<usize>,
    resources: usize,
    findings: usize,
    risk: Option<String>,
    blocks: Vec<Block>,
}
impl Island {
    fn tag_count(&self, key: Option<&str>) -> usize {
        self.blocks.iter().map(|b| b.coverage.count(key)).sum()
    }
}

#[derive(Deserialize)]
pub(super) struct Model {
    mode: String,
    bridges: Vec<String>,
    islands: Vec<Island>,
}
pub(super) struct Data {
    model: Model,
    districts: Option<districts::Districts>,
    decks: Vec<Deck>,
    images: Vec<Arc<Image>>,
    bridges: Vec<drawing::Path>,
    links: usize,
    resources: usize,
    severity: [usize; 4],
    coverage: Coverage,
    groups: Vec<usize>,
    group_counts: BTreeMap<usize, Coverage>,
    gaps: Vec<(usize, String)>,
    least_covered: Vec<(String, usize)>,
    types: Vec<(usize, usize)>,
    affected: usize,
    group_icon: Arc<Image>,
    tag_icon: Arc<Image>,
    scope: Option<usize>,
}
#[derive(Default)]
pub(super) struct Atlas {
    pub(super) spatial: bool,
    pub(super) data: Option<Data>,
    pub(super) scope: Option<usize>,
    pub(super) layer: usize,
    pub(super) key: Option<String>,
    pub(super) details: bool,
    pub(super) hover: Option<usize>,
    pages: [usize; 3],
    camera: districts::Camera,
    summary: bool,
    bounds: Size<Pixels>,
    error: Option<String>,
    pub(super) pending: Option<Task<()>>,
}
fn prepare(e: &Estate, scope: Option<usize>, p: crate::theme::Palette) -> anyhow::Result<Data> {
    use serde_json::json;
    let selected = scope;
    let scope = scope
        .map(|i| e.subscriptions[i].id.as_str())
        .unwrap_or_default();
    let groups = e
        .groups
        .iter()
        .enumerate()
        .map(|(ix, g)| {
            let members = || g.members.iter().map(|&i| &e.rows[i]);
            json!({
                "index":ix, "name":g.name, "id":g.id, "subscriptionId":g.subscription,
                "resourceCount":g.members.len(),
                "findingCount":members().map(|r|r.issues.len()).sum::<usize>(),
                "resourceIds":members().map(|r| &r.resource.id).collect::<Vec<_>>()
            })
        })
        .collect::<Vec<_>>();
    let findings = e
        .findings
        .iter()
        .map(|f| json!({"resourceId":f.resource_id,"severity":f.severity}))
        .collect::<Vec<_>>();
    let resources = e
        .rows
        .iter()
        .map(|r| json!({"id":r.resource.id,"tags":r.tagged().then_some(json!({"tag":true}))}))
        .collect::<Vec<_>>();
    let mut links = 0;
    let edges = e
        .edges
        .iter()
        .map(|l| {
            if selected.is_none_or(|ix| e.in_subscription(&l.source_id, ix)) {
                links += 1;
            }
            json!({"sourceId":l.source_id,"targetId":l.target_id})
        })
        .collect::<Vec<_>>();
    let json = json!({"scope":scope,"estate":{"resourceGroupSummaries":groups,"findings":findings,"resources":resources,"edges":edges}});
    let mut model: Model = serde_json::from_str(&geometry("atlas", json.to_string())?)?;
    let decks = drawing::decks(model.islands.len());
    let mut images = Vec::new();
    let mut coverage = Coverage::default();
    let mut group_counts = BTreeMap::new();
    let mut gaps = Vec::new();
    let mut severity = [0usize; 4];
    for f in &e.findings {
        if selected.is_none_or(|s| {
            f.resource_id
                .as_deref()
                .is_some_and(|id| e.in_subscription(id, s))
        }) {
            severity[f.severity as usize] += 1;
        }
    }
    let mut types = BTreeMap::new();
    let mut affected = 0;
    let mut groups = Vec::new();
    let mut resources = 0;
    for (island, deck) in model.islands.iter_mut().zip(&decks) {
        images.push(drawing::texture(*deck, island.blocks.len(), p)?);
        groups.extend_from_slice(&island.groups);
        resources += island.resources;
        // The shared Atlas model partitions the ordered group members into
        // consecutive blocks. Consume its counts so aggregate towers never
        // pretend to represent one particular service.
        let mut members = island
            .groups
            .iter()
            .flat_map(|&g| e.groups[g].members.iter().copied());
        for block in &mut island.blocks {
            for _ in 0..block.count {
                let Some(ix) = members.next() else {
                    anyhow::bail!("invalid Atlas block count")
                };
                let row = &e.rows[ix];
                if block.count == 1 {
                    block.row = Some(ix);
                }
                affected += usize::from(!row.issues.is_empty());
                types.entry(&row.kind).or_insert((ix, 0usize)).1 += 1;
                coverage.add(row);
                group_counts
                    .entry(row.group)
                    .or_insert_with(Coverage::default)
                    .add(row);
                block.coverage.add(row);
                if let Some(f) = row
                    .issues
                    .iter()
                    .find(|f| f.query_name == "missing_required_tags")
                {
                    let keys = f
                        .detail
                        .as_ref()
                        .and_then(|v| v.get("missing"))
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
                    gaps.push((
                        ix,
                        if keys.is_empty() {
                            f.title.clone()
                        } else {
                            keys
                        },
                    ));
                }
            }
        }
        anyhow::ensure!(members.next().is_none(), "incomplete Atlas partition");
    }
    let mut types = types.into_values().collect::<Vec<_>>();
    types.sort_by_key(|&(ix, n)| (std::cmp::Reverse(n), &e.rows[ix].kind));
    let bridges = drawing::routes(&model);
    let mut keys = coverage.keys.iter().collect::<Vec<_>>();
    keys.sort_by_key(|&(name, count)| (count, name));
    let least_covered = keys
        .into_iter()
        .take(3)
        .map(|(k, &n)| (k.clone(), n))
        .collect();
    Ok(Data {
        least_covered,
        types,
        affected,
        districts: if cfg!(test) {
            None
        } else {
            districts::Districts::new(e, &model, p)
        },
        model,
        decks,
        images,
        bridges,
        links,
        severity,
        resources,
        groups,
        coverage,
        group_counts,
        gaps,
        group_icon: group_art(),
        tag_icon: artwork(
            include_bytes!("../../../../../data/icons/general/10842-icon-service-Tags.svg")
                .to_vec(),
        ),
        scope: selected,
    })
}
impl Maps {
    pub(super) fn prepare_atlas(&mut self, cx: &mut Context<Self>) {
        let scope = self.atlas.scope;
        let estate = self.estate.clone();
        let p = palette(cx);
        let job = cx.background_spawn(async move { prepare(&estate, scope, p) });
        self.atlas.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.atlas.pending = None;
                match result {
                    Ok(data) => {
                        let reset = s
                            .atlas
                            .data
                            .as_ref()
                            .is_none_or(|prev| prev.scope != data.scope);
                        s.atlas.camera.refresh(reset);
                        if reset {
                            s.atlas.pages = [0; 3];
                        }
                        s.atlas.hover = None;
                        s.atlas.data = Some(data);
                        s.atlas.error = None;
                    }
                    Err(err) => s.atlas.error = Some(err.to_string()),
                }
                cx.notify();
            });
        }));
    }
    pub(super) fn overview(&mut self, win: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.atlas.spatial && !self.atlas.details {
            return self.intelligence(win, cx);
        }
        let picture = if self.atlas.spatial && !self.atlas.details {
            self.district_picture(win, cx)
        } else {
            None
        };
        let w = words(cx);
        let d = &w.desktop;
        let a = &d.overview.atlas;
        let p = palette(cx);
        let mut root = v_flex().flex_1().min_w_0();
        if self.atlas.details {
            return root
                .child(
                    div().p_2().child(
                        Button::new("back-atlas")
                            .ghost()
                            .icon(Icon::new(IconName::ArrowLeft))
                            .label(if self.atlas.spatial {
                                a.name.clone()
                            } else {
                                d.overview.title.clone()
                            })
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.atlas.details = false;
                                cx.notify();
                            })),
                    ),
                )
                .child(self.dashboard(cx));
        }
        let Some(data) = &self.atlas.data else {
            return root.child(empty(
                self.atlas.error.as_ref().unwrap_or(&d.shell.loading_title),
                "",
                cx,
            ));
        };
        let e = &self.estate;

        let layers = [
            (&d.overview.resources, IconName::Layers),
            (&d.nav.findings, IconName::TriangleAlert),
            (&a.tags, IconName::Tags),
        ];
        let mut options = vec![(
            d.overview.dashboard.all_subscriptions.clone(),
            None,
            self.atlas.scope.is_none(),
        )];
        options.extend(
            e.subscriptions
                .iter()
                .enumerate()
                .map(|(i, s)| (s.name.clone(), Some(i), self.atlas.scope == Some(i))),
        );
        let title = options
            .iter()
            .find(|o| o.2)
            .map(|o| o.0.clone())
            .unwrap_or_default();
        let toolbar = h_flex()
            .gap_3()
            .px_4()
            .h(px(56.))
            .flex_none()
            .bg(p.panel)
            .border_b_1()
            .border_color(p.border)
            .child(
                Button::new("back-brief")
                    .ghost()
                    .icon(Icon::new(IconName::ArrowLeft))
                    .tooltip(d.overview.title.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.atlas.spatial = false;
                        s.prepare_overview(cx);
                        cx.notify()
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .max_w(rems(13.))
                    .truncate()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(e.snapshot().tenant.clone()),
            )
            .when(data.districts.is_some(), |v| {
                v.child(
                    choice("atlas-summary", self.atlas.summary, cx)
                        .icon(Icon::new(IconName::PanelLeft))
                        .tooltip(w.gpui.district_summary.clone())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.atlas.summary ^= true;
                            cx.notify()
                        })),
                )
            })
            .child(picker(
                Button::new("atlas-scope")
                    .max_w(rems(15.))
                    .label(title)
                    .icon(Icon::new(IconName::KeyRound)),
                options,
                cx.processor(|s, v, _, cx| {
                    if s.atlas.scope != v {
                        s.atlas.scope = v;
                        s.atlas.key = None;
                        s.prepare_atlas(cx);
                        cx.notify()
                    }
                }),
            ))
            .child(div().flex_1())
            .child(h_flex().bg(p.canvas).rounded_lg().p_1().gap_1().children(
                layers.into_iter().enumerate().map(|(i, (name, icon))| {
                    choice(("layer", i), i == self.atlas.layer, cx)
                        .icon(Icon::new(icon))
                        .label(name.clone())
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.atlas.layer = i;
                            s.atlas.hover = None;
                            cx.notify()
                        }))
                }),
            ))
            .child(
                Button::new("details")
                    .ghost()
                    .icon(Icon::new(IconName::ChartPie))
                    .label(a.details.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.atlas.details = true;
                        cx.notify()
                    })),
            );
        root = root.child(toolbar);
        if data.scope != self.atlas.scope {
            return root.child(empty(
                self.atlas.error.as_ref().unwrap_or(&d.shell.loading_title),
                "",
                cx,
            ));
        }
        root.child(
            h_flex()
                .items_stretch()
                .min_h_0()
                .flex_1()
                .when(data.districts.is_none() || self.atlas.summary, |v| {
                    v.child(self.atlas_sidebar(data, cx))
                })
                .child(if let Some(d) = &data.districts {
                    self.district_stage(data, d, picture, cx)
                } else {
                    self.atlas_stage(data, cx)
                }),
        )
    }

    fn focus_island(&mut self, i: usize, hover: bool, cx: &mut Context<Self>) {
        if hover || self.atlas.hover == Some(i) {
            self.atlas.hover = hover.then_some(i);
            cx.notify();
        }
    }

    fn atlas_target(&self, data: &Data, ix: usize) -> GroupTarget {
        let n = self.estate.groups[ix].members.len();
        let tagged = data
            .group_counts
            .get(&ix)
            .map_or(0, |c| c.count(self.atlas.key.as_deref()));
        let layer = match self.atlas.layer {
            2 if tagged == n => 0,
            1 if data
                .group_counts
                .get(&ix)
                .is_none_or(|c| c.severity == [0; 4]) =>
            {
                0
            }
            layer => layer,
        };
        GroupTarget {
            kind: None,
            ix,
            layer,
            key: if layer == 2 {
                self.atlas.key.clone()
            } else {
                None
            },
        }
    }
}

#[derive(Clone)]
struct GroupTarget {
    kind: Option<String>,
    ix: usize,
    layer: usize,
    key: Option<String>,
}
impl GroupTarget {
    fn open(&self, owner: &WeakEntity<Shell>, win: &mut Window, cx: &mut App) {
        let _ = owner.update(cx, |s, cx| {
            if let Some(ws) = &s.workspace {
                ws.explorer.update(cx, |v, cx| {
                    v.group(
                        self.ix,
                        self.layer,
                        self.key.clone(),
                        self.kind.clone(),
                        win,
                        cx,
                    )
                });
                s.show(Route::Estate, win, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::prepare;
    use crate::{
        data::{Estate, Source},
        shell::{Route, tests::open},
        theme::Palette,
    };
    use gpui_kit::{AppContext, TestAppContext, px, test::TestWindowExt};

    #[test]
    fn unit_atlas_counts_resources_once_and_keeps_recorded_gaps() {
        let e = Estate::load(
            Source::default(),
            &azdocs::labels::Labels::builtin().unwrap(),
        )
        .unwrap();
        let data = prepare(&e, None, Palette::read(true).unwrap()).unwrap();
        assert_eq!((data.resources, data.links, data.bridges.len()), (15, 9, 1));
        assert_eq!(data.severity, [2, 1, 3, 0]);
        assert_eq!(data.affected, 5);
        assert_eq!(data.coverage.tagged, 13);
        assert_eq!(data.gaps.len(), 2);
        assert!(
            data.gaps
                .iter()
                .all(|(_, s)| s.contains("env") && s.contains("owner"))
        );
        let mut rows = data
            .model
            .islands
            .iter()
            .flat_map(|i| i.blocks.iter().map(|b| b.row.unwrap()))
            .collect::<Vec<_>>();
        rows.sort();
        assert_eq!(rows, (0..15).collect::<Vec<_>>());
        let dev = e
            .subscriptions
            .iter()
            .position(|s| s.name == "Development")
            .unwrap();
        let data = prepare(&e, Some(dev), Palette::read(false).unwrap()).unwrap();
        assert_eq!((data.resources, data.links, data.bridges.len()), (2, 1, 0));
        assert_eq!(data.severity, [0, 1, 2, 0]);
        assert_eq!(data.gaps.len(), 2);
        assert!(data.coverage.keys.is_empty());
    }

    #[test]
    fn unit_atlas_aggregate_towers_preserve_counts_and_only_singletons_link_to_resources() {
        let mut e = Estate::load(
            Source::default(),
            &azdocs::labels::Labels::builtin().unwrap(),
        )
        .unwrap();
        let estate = std::sync::Arc::get_mut(&mut e).unwrap();
        estate.groups.truncate(1);
        estate.groups[0].members = (0..estate.rows.len()).collect();
        for row in &mut estate.rows {
            row.group = 0;
        }
        let data = prepare(&e, None, Palette::read(false).unwrap()).unwrap();
        let island = &data.model.islands[0];
        assert_eq!(island.blocks.len(), 10);
        assert_eq!(island.blocks.iter().map(|b| b.count).sum::<usize>(), 15);
        assert_eq!(island.tag_count(None), 13);
        assert!(
            island
                .blocks
                .iter()
                .all(|b| b.row.is_some() == (b.count == 1))
        );
    }

    #[gpui_kit::test]
    fn unit_atlas_tag_choice_survives_group_drilldown(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("secondary-1", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("open-atlas", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, w, cx| w.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(win.find(("atlas-service", 0usize)).bounds().size.width > px(15.));
            win.click(("layer", 2usize), cx);
            win.render_frame(cx);
            assert!(win.find("atlas-key").visible());
            win.click(("atlas-key-row", 0usize), cx);
            win.render_frame(cx);
            let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
            let key = maps.read(cx).atlas.key.clone().unwrap();
            win.click(("island", 1usize), cx);
            assert_eq!(shell.read(cx).route, Route::Estate);
            win.press("secondary-[", cx);
            assert_eq!(shell.read(cx).route, Route::Overview);
            assert_eq!(maps.read(cx).atlas.key.as_ref(), Some(&key));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_atlas_service_opens_inspector_in_light_mode(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 960.);
        cx.update_window(window, |_, win, cx| {
            crate::theme::Appearance::Light.apply(win, cx);
            win.render_frame(cx);
            win.press("secondary-1", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("open-atlas", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| win.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click(("layer", 2usize), cx);
            win.render_frame(cx);
            win.click(("atlas-service", 20usize), cx);
            assert_eq!(shell.read(cx).route, Route::Estate);
            assert!(win.find("copy-id").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_atlas_severity_opens_scoped_findings(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 960.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("secondary-1", cx);
            let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
            maps.update(cx, |m, cx| {
                m.atlas.spatial = true;
                m.atlas.scope = m
                    .estate
                    .subscriptions
                    .iter()
                    .position(|s| s.name == "Development");
                m.prepare_atlas(cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click(("layer", 1usize), cx);
            win.render_frame(cx);
            win.click(("atlas-level", 1usize), cx);
            assert_eq!(shell.read(cx).route, Route::Findings);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(win.find("clear-findings-scope").visible());
        })
        .unwrap();
    }
}
