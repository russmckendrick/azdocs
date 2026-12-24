//! How the infrastructure as code view looks: a cover for each language over a
//! window with its files, and beside them what to do with it.
use super::{highlight::highlight_line, *};
use crate::shell::shelf::{
    self, column, destination, framed, heading, picked, press, quiet, setting,
};
use crate::theme::Palette;
use azdocs::model::thousands;
use gpui_kit::component::{Disableable, scroll::ScrollbarAxis};
use std::sync::OnceLock;

/// The corner of a cover, and of the window under it.
const CORNER: f32 = 12.;
const FILES: f32 = 216.;
/// From here a window has room for the files beside the code, and for the code
/// on the covers.
const ROOMY: f32 = 1240.;

fn key(format: IacFormat) -> &'static str {
    match format {
        IacFormat::Bicep | IacFormat::All => "iac-bicep",
        IacFormat::Terraform => "iac-terraform",
        IacFormat::Azcli => "iac-azcli",
    }
}

/// The code on the covers is dark in both modes, as the covers are.
fn dark() -> Palette {
    static DARK: OnceLock<Palette> = OnceLock::new();
    *DARK.get_or_init(|| {
        Palette::read(true).expect("embedded desktop palettes are verified by tests")
    })
}

/// The artwork behind a language's code, in its colour.
fn cover(ix: usize) -> Arc<Image> {
    static COVERS: OnceLock<[Arc<Image>; 3]> = OnceLock::new();
    COVERS.get_or_init(|| {
        dark().codes.map(|color| {
            let tint = |over: Hsla, by: f32| {
                let rgb = Rgba::from(color.blend(over.opacity(by)));
                let part = |v: f32| (v * 255.).round() as u8;
                format!("#{:02x}{:02x}{:02x}", part(rgb.r), part(rgb.g), part(rgb.b))
            };
            let mut svg = include_str!("../../../assets/code-cover.svg").to_owned();
            for (name, color) in [
                ("{{top}}", tint(white(), 0.06)),
                ("{{foot}}", tint(black(), 0.42)),
                ("{{sheet_1}}", tint(white(), 0.14)),
                ("{{sheet_2}}", tint(white(), 0.28)),
                ("{{sheet_3}}", tint(white(), 0.44)),
            ] {
                svg = svg.replace(name, &color);
            }
            artwork(svg.into_bytes())
        })
    })[ix]
        .clone()
}

fn colored(format: IacFormat, line: &str, p: Palette) -> AnyElement {
    if line.is_empty() {
        return " ".into_any_element();
    }
    StyledText::new(line.to_owned())
        .with_highlights(highlight_line(format, line, p))
        .into_any_element()
}

/// Whether a file is one resource group's, and not one for all of them.
fn is_group_file(format: IacFormat, path: &str) -> bool {
    match format {
        IacFormat::Bicep | IacFormat::All => path.starts_with("bicep/modules/"),
        IacFormat::Terraform => !matches!(
            path,
            "terraform/versions.tf"
                | "terraform/variables.tf"
                | "terraform/main.tf"
                | "terraform/imports.tf"
        ),
        IacFormat::Azcli => path != "azcli/deploy.sh",
    }
}

fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

impl Render for IacWorkspace {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let roomy = win.viewport_size().width >= px(ROOMY);
        let covers = h_flex().w_full().gap_2().items_start().children(
            (0..FORMATS.len()).map(|ix| div().flex_1().min_w_0().child(self.tile(ix, roomy, cx))),
        );
        h_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .items_stretch()
            .bg(p.canvas)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .px_6()
                    .pt_4()
                    .pb_5()
                    .gap_3()
                    .child(covers)
                    // In line with the covers, which stand inside their rings.
                    .child(
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .px(px(7.))
                            .child(self.code(self.show_files.unwrap_or(roomy), cx)),
                    ),
            )
            .child(div().flex_none().w(HAIR).bg(p.line))
            .child(self.options(cx))
    }
}

impl IacWorkspace {
    /// A language as the first lines of its own code, over its colour.
    fn tile(&self, ix: usize, roomy: bool, cx: &Context<Self>) -> Div {
        let w = &words(cx).gpui;
        let format = FORMATS[ix];
        let preset = &w.iac_presets[key(format)];
        let active = self.format == format;
        let made = self.made.get(ix);
        let size = made.filter(|made| !made.lines.is_empty()).map(|made| {
            [
                (&w.iac.file_count, made.lines.len()),
                (&w.iac.line_count, made.lines.iter().sum()),
            ]
            .map(|(words, count)| {
                azdocs::labels::fill(words.pick(count), &[("count", &thousands(count))])
            })
        });
        let text = v_flex()
            .absolute()
            .inset_0()
            .p_3()
            .justify_between()
            .text_color(white())
            .child(
                div()
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(white())
                    .child(iac_icon(format)),
            )
            .child(
                v_flex()
                    .child(
                        div()
                            .text_size(px(17.))
                            .line_height(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child(preset.label.clone()),
                    )
                    .children(size.map(|[files, lines]| {
                        v_flex()
                            .text_xs()
                            .line_height(px(15.))
                            .text_color(white().opacity(0.85))
                            .child(files)
                            .child(lines)
                    })),
            );
        let face = div()
            .relative()
            .w_full()
            .h(px(if roomy { 138. } else { 112. }))
            .rounded(px(CORNER))
            // Until the artwork is there.
            .bg(palette(cx).codes[ix])
            .shadow(shelf::page_shadow(false))
            .group_hover(key(format), |v| v.shadow(shelf::page_shadow(true)))
            .child(
                div()
                    .size_full()
                    .relative()
                    .rounded(px(CORNER))
                    .overflow_hidden()
                    .child(
                        img(cover(ix))
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(CORNER))
                            .object_fit(ObjectFit::Cover),
                    )
                    .when(roomy, |v| {
                        v.children(made.map(|made| self.excerpt(format, made, cx)))
                    })
                    .child(text),
            );
        div()
            .relative()
            .group(key(format))
            .child(framed(face, CORNER, active, cx))
            .child(
                press(
                    key(format),
                    CORNER,
                    active,
                    format!("{}. {}", preset.label, preset.detail),
                    cx,
                )
                .on_click(cx.listener(move |s, _, _, cx| s.set_format(format, cx))),
            )
    }

    /// A window on the first code that is not a comment. A picture of it: too
    /// small to read, and running out of the cover as a page would.
    fn excerpt(&self, format: IacFormat, made: &Made, cx: &App) -> Div {
        let p = dark();
        let code = made.bundle.files.first().map_or("", |file| &file.content);
        let lines = code
            .lines()
            .filter(|line| !line.trim().is_empty())
            .skip_while(|line| line.starts_with('#') || line.starts_with("//"))
            .take(11)
            .map(|line| {
                div()
                    .h(px(11.))
                    .whitespace_nowrap()
                    .child(colored(format, line, p))
            });
        v_flex()
            .absolute()
            .left(relative(0.44))
            .top(px(20.))
            .w(px(360.))
            .h(px(160.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(p.sheet)
            .border(HAIR)
            .border_color(p.border)
            .shadow(shelf::page_shadow(true))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(15.))
                    .px(px(7.))
                    .gap(px(3.5))
                    .children(
                        [p.danger, p.warning, p.success]
                            .map(|color| div().size(px(5.)).rounded_full().bg(color)),
                    ),
            )
            .child(
                v_flex()
                    .px(px(9.))
                    .pt(px(2.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(px(7.5))
                    .line_height(px(11.))
                    .text_color(p.text)
                    .children(lines),
            )
    }

    /// The window with the files and the code.
    fn code(&self, files: bool, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.gpui.iac;
        let p = palette(cx);
        let window = card(cx).flex_1().min_h_0().bg(p.sheet).overflow_hidden();
        let Some(made) = self.made() else {
            return window;
        };
        if made.bundle.files.is_empty() || made.bundle.total_resources == 0 {
            let detail = made.problem.as_ref().unwrap_or(&t.nothing_detail);
            return window.child(empty(&t.nothing, detail, cx));
        }
        let head = h_flex()
            .flex_none()
            .h(px(42.))
            .px_2()
            .gap_1()
            .border_b(HAIR)
            .border_color(p.line)
            .child(
                Button::new("iac-files")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::PanelLeft).small())
                    .toggled(files)
                    .tooltip(if files {
                        t.hide_files.clone()
                    } else {
                        t.show_files.clone()
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.show_files = Some(!files);
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .id("iac-tabs")
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .overflow_x_scroll()
                    .children(self.open_tabs.iter().map(|file| self.tab(*file, cx))),
            )
            .child(
                Button::new("iac-copy-file")
                    .ghost()
                    .small()
                    .icon(Icon::new(if self.copied {
                        IconName::Check
                    } else {
                        IconName::Copy
                    }))
                    .label(t.copy_file.clone())
                    .on_click(cx.listener(|s, _, _, cx| s.copy_file(cx))),
            );
        let path = made.bundle.files[self.selected_file].path.split('/');
        let count = self.lines.len();
        let foot = h_flex()
            .flex_none()
            .h(px(28.))
            .px_3()
            .gap_3()
            .border_t(HAIR)
            .border_color(p.line)
            .text_xs()
            .text_color(p.secondary)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .overflow_hidden()
                    .children(path.enumerate().map(|(i, part)| {
                        h_flex()
                            .flex_none()
                            .gap_1()
                            .when(i > 0, |v| {
                                v.child(Icon::new(IconName::ChevronRight).xsmall())
                            })
                            .child(part.to_owned())
                    })),
            )
            .child(match self.selected_line {
                Some(line) => {
                    azdocs::labels::fill(&t.line, &[("line", &(line + 1)), ("count", &count)])
                }
                None => azdocs::labels::fill(t.line_count.pick(count), &[("count", &count)]),
            })
            .child(w.gpui.iac_presets[key(self.format)].language.clone());
        window
            .child(head)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .when(files, |v| v.child(self.tree(made, cx)))
                    .child(self.lines(cx)),
            )
            .child(foot)
    }

    fn tab(&self, file: usize, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let path = self
            .files()
            .get(file)
            .map_or("", |file| file.path.as_str())
            .to_owned();
        let active = file == self.selected_file;
        h_flex()
            .id(("iac-editor-tab", file))
            .flex_none()
            .h(px(28.))
            .px_3()
            .gap_1p5()
            .rounded_full()
            .cursor_pointer()
            .text_xs()
            .map(|v| {
                if active {
                    v.bg(p.selected).font_weight(FontWeight::SEMIBOLD)
                } else {
                    v.text_color(p.secondary).hover(|v| v.bg(p.hover))
                }
            })
            .on_click(cx.listener(move |s, _, _, cx| s.select_file(file, cx)))
            .child(iac_icon(self.format).size(px(14.)))
            .child(name(&path).to_owned())
            .when(self.open_tabs.len() > 1, |v| {
                v.child(
                    Button::new(("iac-tab-close", file))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::X).xsmall())
                        .tooltip(azdocs::labels::fill(
                            &words(cx).gpui.iac.close_file,
                            &[("name", &name(&path))],
                        ))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.close_tab(file, cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn tree(&self, made: &Made, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let (groups, shared): (Vec<_>, Vec<_>) = made
            .bundle
            .files
            .iter()
            .enumerate()
            .partition(|(_, file)| is_group_file(self.format, &file.path));
        let entry = |(ix, file): (usize, &iac::GeneratedFile), stem: bool| {
            let active = ix == self.selected_file;
            let full = name(&file.path);
            // They all end the same under their heading, and the names are long.
            let shown = match full.rsplit_once('.') {
                Some((stem_only, _)) if stem => stem_only,
                _ => full,
            };
            let blank = made.blanks.iter().any(|(file, _)| *file == ix);
            row(("iac-file", ix), active, cx)
                .w_full()
                .h(px(28.))
                .px_2()
                .justify_start()
                .toggled(active)
                .tooltip(file.path.clone())
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_1p5()
                        .text_xs()
                        .child(div().flex_1().min_w_0().truncate().child(shown.to_owned()))
                        .when(blank, |v| v.child(dot(on_row(active, p.warning, cx))))
                        .child(tally(made.lines[ix], active, cx)),
                )
                .on_click(cx.listener(move |s, _, _, cx| s.select_file(ix, cx)))
        };
        let head = |title: &str, count_of: usize| {
            h_flex()
                .px_2()
                .pt_2p5()
                .pb_1()
                .justify_between()
                .child(caption(title, cx))
                .child(count(count_of, cx))
        };
        v_flex()
            .flex_none()
            .w(px(FILES))
            .min_h_0()
            .bg(p.canvas)
            .border_r(HAIR)
            .border_color(p.line)
            .child(
                div()
                    .id("iac-file-list")
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&self.file_scroll)
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .px_2()
                            .pb_2()
                            .gap_0p5()
                            .child(head(&w.gpui.iac.files, shared.len()))
                            .children(shared.into_iter().map(|file| entry(file, false)))
                            .when(!groups.is_empty(), |v| {
                                v.child(head(&w.common.columns.resource_groups, groups.len()))
                                    .children(groups.into_iter().map(|file| entry(file, true)))
                            }),
                    ),
            )
    }

    fn lines(&self, cx: &Context<Self>) -> Div {
        let format = self.format;
        // Wide enough for the last number, so the code does not shift.
        let gutter = px(20. + 7.5 * self.lines.len().to_string().len().max(3) as f32);
        let code = uniform_list(
            "iac-code-lines",
            self.lines.len(),
            cx.processor(move |s, range: Range<usize>, _, cx| {
                let p = palette(cx);
                let mono = cx.theme().mono_font_family.clone();
                range
                    .map(|ix| {
                        let line = s.lines.get(ix).map_or("", String::as_str);
                        let selected = s.selected_line == Some(ix);
                        let blank = line.contains("TODO:");
                        h_flex()
                            .id(("iac-line", ix))
                            .min_w_full()
                            .h(px(22.))
                            .font_family(mono.clone())
                            .text_xs()
                            .when(blank, |v| v.bg(p.warning.opacity(0.1)))
                            .when(selected, |v| v.bg(p.selected))
                            .hover(|v| v.bg(p.hover))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.selected_line = Some(ix);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_none()
                                    .w(gutter)
                                    .pr_3()
                                    .text_right()
                                    .text_color(if selected { p.accent } else { p.secondary })
                                    .child((ix + 1).to_string()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .pr_6()
                                    .whitespace_nowrap()
                                    .child(colored(format, line, p)),
                            )
                    })
                    .collect()
            }),
        )
        .size_full()
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(Some(self.longest))
        .track_scroll(&self.code_scroll);
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .py_2()
            .child(code)
            .scrollbar(&self.code_scroll, ScrollbarAxis::Both)
    }

    fn options(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.desktop.exports;
        let preset = &w.gpui.iac_presets[key(self.format)];
        let body = v_flex()
            .child(heading(&preset.action, &preset.detail, cx))
            .child(titled(&t.scope_title, None, self.scope_choices(cx), cx))
            .children(
                self.made()
                    .filter(|made| made.bundle.total_resources > 0)
                    .map(|made| {
                        v_flex()
                            .gap_5()
                            .child(titled(
                                &w.gpui.iac.coverage,
                                None,
                                self.coverage(&made.bundle, cx),
                                cx,
                            ))
                            .child(titled(&w.gpui.iac.checks, None, self.checks(made, cx), cx))
                    }),
            );
        let foot = v_flex()
            .children(self.saved.as_ref().map(|saved| self.saved(saved, cx)))
            .child(destination(
                self.destination.as_deref(),
                plain("iac-folder")
                    .on_click(cx.listener(|s, _, win, cx| s.choose_folder(false, win, cx))),
                cx,
            ))
            .child(
                primary("iac-export-folder")
                    .w_full()
                    .label(azdocs::labels::fill(
                        &t.run_action,
                        &[("preset", &preset.action)],
                    ))
                    .disabled(self.saving || self.making.is_some() || self.files().is_empty())
                    .on_click(cx.listener(|s, _, win, cx| {
                        if s.destination.is_some() {
                            s.save(cx);
                        } else {
                            s.choose_folder(true, win, cx);
                        }
                    })),
            );
        column("iac-options", body, foot, cx)
    }

    fn scope_choices(&self, cx: &Context<Self>) -> Div {
        let t = &words(cx).desktop.exports;
        let e = &self.estate;
        let any = || t.scope_any.clone();
        let subscription = self
            .subscription
            .map_or_else(any, |i| e.subscriptions[i].name.clone());
        let group_name = self.group.map_or_else(any, |i| e.groups[i].name.clone());
        let lines = [
            setting(
                &t.scope_subscription,
                picker(
                    picked("iac-sub", subscription),
                    shelf::subscriptions(e, self.subscription, &t.scope_any),
                    cx.processor(|s, v, _, cx| s.choose(v, None, cx)),
                ),
            ),
            setting(
                &t.scope_resource_group,
                picker(
                    picked("iac-group", group_name),
                    shelf::groups(e, self.subscription, self.group, &t.scope_any),
                    cx.processor(|s, v, _, cx| s.choose(s.subscription, v, cx)),
                ),
            ),
        ];
        v_flex()
            .gap_2()
            .child(group(cx).child(rows(lines, (0., 0.), cx)))
            .when(self.subscription.is_some() || self.group.is_some(), |v| {
                v.child(
                    div().px_1().child(
                        Button::new("iac-reset-scope")
                            .ghost()
                            .small()
                            .label(t.scope_reset.clone())
                            .on_click(cx.listener(|s, _, _, cx| s.choose(None, None, cx))),
                    ),
                )
            })
    }

    /// How much is written in its own type, and how much needs a closer look.
    fn coverage(&self, bundle: &GeneratedBundle, cx: &App) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let parts = [
            (&w.gpui.iac.native, bundle.native_resources, p.resources),
            (&w.gpui.iac.fallback, bundle.fallback_resources, p.warning),
        ];
        let total = bundle.total_resources;
        group(cx)
            .py_3()
            .gap_2p5()
            .child(
                h_flex()
                    .items_baseline()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(26.))
                            .line_height(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child(figures(thousands(total))),
                    )
                    .child(
                        div()
                            .text_color(p.secondary)
                            .child(w.common.plurals.resource.pick(total).to_owned()),
                    ),
            )
            .child(h_flex().w_full().h_2().gap(px(2.)).children(
                parts.iter().filter(|part| part.1 > 0).map(|part| {
                    div()
                        .h_full()
                        .min_w(px(4.))
                        .rounded_full()
                        .bg(part.2)
                        .flex_basis(px(0.))
                        .flex_grow(part.1 as f32)
                }),
            ))
            .child(v_flex().gap_1().children(parts.map(|(name, count, color)| {
                h_flex()
                    .gap_2()
                    .child(dot(color))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .child(figures(thousands(count)))
            })))
    }

    /// What the code cannot know, in the order to deal with it.
    fn checks(&self, made: &Made, cx: &Context<Self>) -> Div {
        let w = &words(cx).gpui;
        let p = palette(cx);
        let count = made.blanks.len();
        let blanks = (count > 0).then(|| {
            h_flex()
                .min_h(px(42.))
                .gap_2()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .small()
                        .text_color(p.warning_text),
                )
                .child(div().flex_1().min_w_0().child(azdocs::labels::fill(
                    w.iac.todos.pick(count),
                    &[("count", &count)],
                )))
                .child(
                    plain("iac-next-todo")
                        .small()
                        .label(w.iac.next.clone())
                        .on_click(cx.listener(|s, _, _, cx| s.next_blank(cx))),
                )
                .into_any_element()
        });
        let notes = made.bundle.notes.iter().enumerate().map(|(ix, note)| {
            let full = note.clone();
            div()
                .id(("iac-note", ix))
                .py_2()
                .text_xs()
                .line_height(px(16.))
                .text_color(p.secondary)
                // One names every type it is about, which can be dozens.
                .line_clamp(4)
                .text_ellipsis()
                .tooltip(move |win, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(full.clone()).build(win, cx)
                })
                .child(note.clone())
                .into_any_element()
        });
        let includes = &w.iac_presets[key(self.format)].includes;
        let list: Vec<_> = blanks.into_iter().chain(notes).collect();
        v_flex()
            .gap_2()
            .when(!list.is_empty(), |v| {
                v.child(group(cx).child(rows(list, (0., 0.), cx)))
            })
            .child(quiet(includes, cx).px_3())
    }

    fn saved(&self, saved: &Result<(usize, PathBuf), String>, cx: &App) -> Div {
        match saved {
            Ok((count, folder)) => {
                let folder = folder.clone();
                group(cx).py_2().child(
                    h_flex().gap_2().child(shelf::written(*count, cx)).child(
                        Button::new("iac-reveal")
                            .link()
                            .small()
                            .tooltip(folder.display().to_string())
                            .label(words(cx).desktop.exports.reveal.clone())
                            .on_click(move |_, _, cx| cx.reveal_path(&folder)),
                    ),
                )
            }
            Err(error) => note(error, cx),
        }
    }
}
