//! The Reports & IaC page: what can be exported, shown as what it will look like, and
//! beside it how to export the one that is picked.
use super::*;
use crate::shell::shelf::{
    column, destination, file_name, framed, groups, heading, page_shadow, picked, press, quiet,
    setting, subscriptions, written,
};
use azdocs::report::preview;
use gpui_kit::component::switch::Switch;

/// The corner of a page. Paper is all but square.
const CORNER: f32 = 5.;

impl Tools {
    pub(super) fn exports(&self, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .bg(p.canvas)
            .child(
                div().flex_1().min_w_0().h_full().child(
                    div()
                        .id("export-gallery")
                        .size_full()
                        .overflow_y_scrollbar()
                        .child(self.gallery(win, cx)),
                ),
            )
            .child(div().flex_none().w(HAIR).bg(p.line))
            .child(self.options(cx))
    }

    /// How wide the shelves are. They fill the page, until a cover would be taller
    /// than the window that it is chosen in.
    fn shelf_width(win: &Window) -> f32 {
        let seen = win.viewport_size();
        let room = seen.width.as_f32() - 212. - 304. - 48.;
        let tallest = (seen.height.as_f32() - 172.).max(280.);
        room.min(tallest * preview::PAGE * 3. + 24.).max(300.)
    }

    /// Draws the pictures again when they are shown much larger or smaller than
    /// they were drawn for.
    pub(super) fn sharpen(&mut self, win: &Window, cx: &mut Context<Self>) {
        let detail = if Self::shelf_width(win) > 1000. { 2 } else { 1 };
        if self.detail != detail {
            self.detail = detail;
            self.draw(cx);
        }
    }

    fn gallery(&self, win: &Window, cx: &Context<Self>) -> Div {
        let t = &words(cx).desktop.exports;
        let shelf = |title: &str, items: Div| {
            v_flex()
                .gap_2()
                // In line with the pictures, which stand inside their rings.
                .child(div().px(px(7.)).child(caption(title, cx)))
                .child(items)
        };
        let line = || h_flex().w_full().items_start().gap_3();
        let reports = if self.export.paper == Paper::PowerPoint {
            // Slides are wide, so the picked deck takes the front of the shelf
            // and the others stand beside it.
            let front = if self.export.preset.report().is_some() {
                self.export.preset
            } else {
                Preset::default()
            };
            let others = Preset::REPORTS.into_iter().filter(|item| *item != front);
            line()
                .child(
                    div()
                        .min_w_0()
                        .flex_grow(2.1)
                        .flex_basis(px(0.))
                        .child(reveal(front.id(), self.tile(front, preview::SLIDE, cx))),
                )
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_grow(1.)
                        .flex_basis(px(0.))
                        .gap_2()
                        .children(others.map(|item| self.tile(item, preview::SLIDE, cx))),
                )
        } else {
            line().children(Preset::REPORTS.map(|item| self.tile(item, preview::PAGE, cx).flex_1()))
        };
        let workbooks = line()
            .children(Preset::WORKBOOKS.map(|item| self.tile(item, preview::SHEET, cx).flex_1()));
        v_flex()
            .w_full()
            .max_w(px(Self::shelf_width(win) + 48.))
            .mx_auto()
            .px_6()
            .py_5()
            .gap_6()
            .child(shelf(&t.reports, reports))
            .child(shelf(&t.workbooks, workbooks))
    }

    /// One export as a picture of itself, over its name.
    fn tile(&self, item: Preset, ratio: f32, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let words = item.labels(w);
        let active = item == self.export.preset;
        let paper = if item.report().is_some() {
            self.export.paper
        } else {
            Paper::Pdf
        };
        let picture = self.pictures.get(&(item, paper));
        let face = div()
            .w_full()
            .aspect_ratio(ratio)
            .rounded(px(CORNER))
            // Solid, or the shadow would show through a page not drawn yet.
            .bg(p.sheet)
            .shadow(page_shadow(false))
            .group_hover(item.id(), |v| v.shadow(page_shadow(true)))
            .map(|v| match picture {
                Some(picture) => v.child(
                    img(picture.clone())
                        .size_full()
                        .rounded(px(CORNER))
                        .object_fit(ObjectFit::Cover),
                ),
                // Nothing to draw it from yet, or no database to read.
                None => v
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(item.icon()).large().text_color(p.secondary)),
            });
        v_flex()
            .relative()
            .group(item.id())
            .min_w_0()
            .gap_1()
            .pb_1()
            .child(framed(face, CORNER, active, cx))
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(words.label.clone()),
                    )
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(words.includes.clone()),
                    ),
            )
            .child(
                press(
                    item.id(),
                    CORNER,
                    active,
                    format!("{}. {}", words.label, words.detail),
                    cx,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.export.preset = item;
                    s.files.clear();
                    cx.notify()
                })),
            )
    }

    fn options(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.desktop.exports;
        let job = &self.export;
        let preset = job.preset.labels(w);
        let mut body = v_flex().child(heading(&preset.label, &preset.detail, cx));
        if job.preset.report().is_some() {
            body = body.child(titled(&t.format, None, self.format(cx), cx));
        }
        body = body.child(titled(&t.scope_title, None, self.scope(cx), cx));
        if self.themes.len() > 1 {
            body = body.child(self.styles(cx));
        }

        let mut foot = v_flex().children(self.done(cx)).child(destination(
            job.destination.as_deref(),
            plain("folder").on_click(cx.listener(|s, _, win, cx| s.choose_folder(false, win, cx))),
            cx,
        ));
        foot = foot.child(
            primary("generate")
                .w_full()
                .label(azdocs::labels::fill(
                    &t.run_action,
                    &[("preset", &preset.action)],
                ))
                .disabled(self.running() || self.document.is_none())
                .on_click(cx.listener(|s, _, win, cx| {
                    if s.export.destination.is_some() {
                        s.write(win, cx);
                    } else {
                        s.choose_folder(true, win, cx);
                    }
                })),
        );
        column("export-options", body, foot, cx)
    }

    fn format(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.desktop.exports;
        let job = &self.export;
        let papers = segments(cx).w_full().children(Paper::ALL.map(|paper| {
            segment(paper.id(), paper == job.paper, cx)
                .flex_1()
                .px_1()
                .label(paper.labels(w).label.clone())
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.export.paper = paper;
                    s.files.clear();
                    cx.notify()
                }))
        }));
        v_flex()
            .gap_2()
            .child(papers)
            .child(quiet(&job.paper.labels(w).detail, cx).px_3())
            .when(job.paper.holds_everything(), |v| {
                v.child(
                    group(cx)
                        .py_2p5()
                        .gap_1()
                        .child(
                            h_flex()
                                .justify_between()
                                .gap_3()
                                .child(t.everything.clone())
                                .child(
                                    Switch::new("everything")
                                        .checked(job.everything)
                                        .accessibility_label(t.everything.clone())
                                        .on_change(cx.listener(|s, checked, _, cx| {
                                            s.export.everything = *checked;
                                            s.draw(cx);
                                            cx.notify()
                                        })),
                                ),
                        )
                        .child(quiet(&t.everything_detail, cx)),
                )
            })
    }

    fn scope(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.desktop.exports;
        let e = &self.estate;
        let job = &self.export;
        let any = || t.scope_any.clone();
        let subs = subscriptions(e, job.subscription, &t.scope_any);
        let groups = groups(e, job.subscription, job.group, &t.scope_any);
        let mut lines = vec![
            setting(
                &t.scope_subscription,
                picker(
                    picked(
                        "export-sub",
                        job.subscription
                            .map_or_else(any, |i| e.subscriptions[i].name.clone()),
                    ),
                    subs,
                    cx.processor(|s, v, _, cx| {
                        s.export.subscription = v;
                        s.export.group = None;
                        s.draw(cx);
                        cx.notify();
                    }),
                ),
            ),
            setting(
                &t.scope_resource_group,
                picker(
                    picked(
                        "export-group",
                        job.group.map_or_else(any, |i| e.groups[i].name.clone()),
                    ),
                    groups,
                    cx.processor(|s, v, _, cx| {
                        s.export.group = v;
                        if let Some(group) = v {
                            s.set_export_scope(explorer::Scope::Group(group));
                        }
                        s.draw(cx);
                        cx.notify();
                    }),
                ),
            ),
        ];
        // A diagram holds no findings.
        if job.preset != Preset::Diagram {
            let level = |value: SeverityArg| {
                w.common
                    .severity
                    .get(azdocs::model::Severity::from(value).as_str())
                    .label
                    .clone()
            };
            let mut opts = vec![(any(), None, job.severity.is_none())];
            opts.extend(
                [
                    SeverityArg::High,
                    SeverityArg::Medium,
                    SeverityArg::Low,
                    SeverityArg::Info,
                ]
                .map(|v| (level(v), Some(v), job.severity == Some(v))),
            );
            lines.push(setting(
                &t.scope_severity,
                picker(
                    picked("export-sev", job.severity.map_or_else(any, level)),
                    opts,
                    cx.processor(|s, v, _, cx| {
                        s.export.severity = v;
                        s.draw(cx);
                        cx.notify();
                    }),
                ),
            ));
        }
        let limited = job.subscription.is_some() || job.group.is_some() || job.severity.is_some();
        v_flex()
            .gap_2()
            .child(group(cx).child(rows(lines, (0., 0.), cx)))
            .child(quiet(&w.gpui.export_scope_hint, cx).px_3())
            .when(limited, |v| {
                v.child(
                    div().px_1().child(
                        Button::new("export-reset-scope")
                            .ghost()
                            .small()
                            .label(t.scope_reset.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.export.subscription = None;
                                s.export.group = None;
                                s.export.severity = None;
                                s.draw(cx);
                                cx.notify();
                            })),
                    ),
                )
            })
    }

    /// Only there for somebody who has written a theme of their own.
    fn styles(&self, cx: &Context<Self>) -> Div {
        let t = &words(cx).desktop.exports;
        let theme = self.theme().unwrap_or_else(|| self.configured.clone());
        let title = self
            .themes
            .iter()
            .find(|style| style.name == theme)
            .map_or_else(|| theme.clone(), |style| style.title.clone());
        let opts = self
            .themes
            .iter()
            .map(|style| (style.title.clone(), style.name.clone(), style.name == theme))
            .collect();
        group(cx).child(setting(
            &t.theme,
            picker(
                picked("export-style", title),
                opts,
                cx.processor(|s, name: String, _, cx| {
                    s.export.theme = (name != s.configured).then_some(name);
                    s.draw(cx);
                    cx.notify();
                }),
            ),
        ))
    }

    /// What the last export wrote.
    fn done(&self, cx: &Context<Self>) -> Option<Div> {
        if self.files.is_empty() {
            return None;
        }
        let t = &words(cx).desktop.exports;
        Some(
            group(cx).py_2().child(written(self.files.len(), cx)).child(
                v_flex()
                    .id("export-files")
                    .max_h(px(132.))
                    .overflow_y_scroll()
                    .children(self.files.iter().enumerate().map(|(ix, path)| {
                        let shown = path.clone();
                        h_flex()
                            .min_h(px(30.))
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .child(file_name(path)),
                            )
                            .child(
                                Button::new(("file", ix))
                                    .link()
                                    .small()
                                    .tooltip(path.display().to_string())
                                    .label(t.reveal.clone())
                                    .on_click(move |_, _, cx| cx.reveal_path(&shown)),
                            )
                    })),
            ),
        )
    }

    /// Ask where to write, and then write when that is what the ask was for.
    fn choose_folder(&mut self, then: bool, win: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = ask.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update_in(cx, |s, win, cx| {
                    s.export.destination = Some(path);
                    s.files.clear();
                    if then {
                        s.write(win, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn write(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.document.clone() else {
            return;
        };
        let job = jobs::Export {
            theme: self.theme(),
            ..self.export.clone()
        };
        let e = self.estate.clone();
        self.files.clear();
        self.run(
            words(cx).desktop.exports.generating.clone(),
            Job::Export,
            win,
            cx,
            move |w, cancel, _| job.write(&e, &doc, &w, &cancel),
        );
    }
}
