use super::*;
use azdocs::{
    cli::IacFormat,
    iac::{self, GeneratedBundle, IacContext},
    report::ReportScope,
};
use gpui_kit::component::{ActiveTheme, scroll::ScrollableElement};
use std::ops::Range;

pub(super) struct IacWorkspace {
    estate: Arc<Estate>,
    format: IacFormat,
    subscription: Option<usize>,
    group: Option<usize>,
    bundle: GeneratedBundle,
    selected_file: usize,
    open_tabs: Vec<usize>,
    lines: Vec<String>,
    todo_lines: Vec<usize>,
    selected_line: Option<usize>,
    file_scroll: ScrollHandle,
    code_scroll: UniformListScrollHandle,
    status: Option<String>,
    copied: bool,
}

impl IacWorkspace {
    pub(super) fn new(estate: Arc<Estate>, _win: &mut Window, _cx: &mut Context<Self>) -> Self {
        let mut ws = Self {
            estate,
            format: IacFormat::Bicep,
            subscription: None,
            group: None,
            bundle: GeneratedBundle::default(),
            selected_file: 0,
            open_tabs: Vec::new(),
            lines: Vec::new(),
            todo_lines: Vec::new(),
            selected_line: None,
            file_scroll: ScrollHandle::new(),
            code_scroll: UniformListScrollHandle::new(),
            status: None,
            copied: false,
        };
        ws.rebuild();
        ws
    }

    pub(super) fn set_format(&mut self, format: IacFormat, cx: &mut Context<Self>) {
        let format = match format {
            IacFormat::All => IacFormat::Bicep,
            other => other,
        };
        if self.format != format {
            self.format = format;
            self.status = None;
            self.copied = false;
            self.rebuild();
            cx.notify();
        }
    }

    pub(super) fn set_scope(&mut self, scope: explorer::Scope, cx: &mut Context<Self>) {
        let (sub, group) = match scope {
            explorer::Scope::All => (None, None),
            explorer::Scope::Subscription(i) => (Some(i), None),
            explorer::Scope::Group(i) => (
                self.estate
                    .subscriptions
                    .iter()
                    .position(|v| v.id == self.estate.groups[i].subscription),
                Some(i),
            ),
        };
        if self.subscription != sub || self.group != group {
            self.subscription = sub;
            self.group = group;
            self.status = None;
            self.copied = false;
            self.rebuild();
            cx.notify();
        }
    }

    fn scope(&self) -> ReportScope {
        let subscription = self
            .subscription
            .and_then(|i| self.estate.subscriptions.get(i))
            .map(|s| s.id.clone());
        let resource_group = self
            .group
            .and_then(|i| self.estate.groups.get(i))
            .map(|g| g.name.clone());
        ReportScope {
            subscription,
            resource_group,
            min_severity: None,
        }
    }

    fn rebuild(&mut self) {
        let snap = self.estate.snapshot();
        let resources = self
            .estate
            .rows
            .iter()
            .map(|r| r.resource.clone())
            .collect();
        let ctx = IacContext::from_parts(
            snap.id.clone(),
            snap.date.clone(),
            snap.tenant.clone(),
            self.estate.source_subs.clone(),
            self.estate.source_groups.clone(),
            resources,
            self.estate.edges.clone(),
            &self.scope(),
        );
        self.bundle = match self.format {
            IacFormat::Bicep | IacFormat::All => iac::bicep::render(&ctx),
            IacFormat::Terraform => iac::terraform::render(&ctx).unwrap_or_default(),
            IacFormat::Azcli => iac::azcli::render(&ctx).unwrap_or_default(),
        };
        self.selected_file = 0;
        self.open_tabs = if self.bundle.files.is_empty() {
            Vec::new()
        } else {
            vec![0]
        };
        self.load_selected_lines();
    }

    fn select_file(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.bundle.files.len() {
            if !self.open_tabs.contains(&ix) {
                self.open_tabs.push(ix);
            }
            self.selected_file = ix;
            self.copied = false;
            self.load_selected_lines();
            self.code_scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    fn close_tab(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.open_tabs.len() <= 1 {
            return;
        }
        if let Some(pos) = self.open_tabs.iter().position(|&t| t == ix) {
            self.open_tabs.remove(pos);
            if self.selected_file == ix {
                let next = self.open_tabs[pos.min(self.open_tabs.len() - 1)];
                self.selected_file = next;
                self.copied = false;
                self.load_selected_lines();
                self.code_scroll.scroll_to_item(0, ScrollStrategy::Top);
            }
            cx.notify();
        }
    }

    fn jump_next_todo(&mut self, cx: &mut Context<Self>) {
        if self.todo_lines.is_empty() {
            return;
        }
        let current = self.selected_line.unwrap_or(usize::MAX);
        let next = self
            .todo_lines
            .iter()
            .copied()
            .find(|&ln| current == usize::MAX || ln > current)
            .unwrap_or(self.todo_lines[0]);
        self.selected_line = Some(next);
        self.code_scroll
            .scroll_to_item(next, ScrollStrategy::Center);
        cx.notify();
    }

    fn load_selected_lines(&mut self) {
        self.selected_line = None;
        self.lines = self
            .bundle
            .files
            .get(self.selected_file)
            .map(|f| f.content.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        self.todo_lines = self
            .lines
            .iter()
            .enumerate()
            .filter_map(|(ix, line)| line.contains("TODO").then_some(ix))
            .collect();
    }

    fn copy_current_file(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.bundle.files.get(self.selected_file) {
            cx.write_to_clipboard(ClipboardItem::new_string(file.content.clone()));
            self.copied = true;
            self.status = Some(format!("Copied {}", file.path));
            cx.notify();
        }
    }

    fn export_to_folder(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: None,
        });
        let bundle = self.bundle.clone();
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = ask.await
                && let Some(dir) = paths.pop()
            {
                let result = iac::write_bundle(&bundle, &dir);
                let _ = this.update(cx, |s, cx| {
                    s.copied = false;
                    s.status = Some(match result {
                        Ok(summary) => format!(
                            "Exported {} files to {}",
                            summary.written_files.len(),
                            dir.display()
                        ),
                        Err(err) => err.to_string(),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn language_name(&self) -> &'static str {
        match self.format {
            IacFormat::Bicep | IacFormat::All => "Bicep",
            IacFormat::Terraform => "Terraform HCL",
            IacFormat::Azcli => "Bash · Azure CLI",
        }
    }

    fn format_segment(
        &self,
        id: &'static str,
        format: IacFormat,
        preset_key: &'static str,
        cx: &Context<Self>,
    ) -> Button {
        let p = palette(cx);
        let w = &words(cx).gpui;
        let active = self.format == format;
        Button::new(id)
            .ghost()
            .small()
            .h_7()
            .px_2p5()
            .rounded_md()
            .toggled(active)
            .when(active, |b| b.bg(p.panel))
            .child(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(iac_icon(format))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active { p.text } else { p.secondary })
                            .child(w.iac_presets[preset_key].label.clone()),
                    ),
            )
            .on_click(cx.listener(move |s, _, _, cx| s.set_format(format, cx)))
    }
}

fn is_group_file(format: IacFormat, rel_path: &str) -> bool {
    match format {
        IacFormat::Bicep | IacFormat::All => rel_path.starts_with("bicep/modules/"),
        IacFormat::Terraform => !matches!(
            rel_path,
            "terraform/versions.tf"
                | "terraform/variables.tf"
                | "terraform/main.tf"
                | "terraform/imports.tf"
        ),
        IacFormat::Azcli => rel_path != "azcli/deploy.sh",
    }
}

impl Render for IacWorkspace {
    fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let w = words(cx);
        let t = &w.desktop.exports;
        let g = &w.gpui;
        let e = &self.estate;
        let mono = cx.theme().mono_font_family.clone();

        let mut subs = vec![(t.scope_any.clone(), None, self.subscription.is_none())];
        subs.extend(
            e.subscriptions
                .iter()
                .enumerate()
                .map(|(i, sub)| (sub.name.clone(), Some(i), self.subscription == Some(i))),
        );
        let mut groups = vec![(t.scope_any.clone(), None, self.group.is_none())];
        groups.extend(
            e.groups
                .iter()
                .enumerate()
                .filter(|(_, grp)| {
                    self.subscription
                        .is_none_or(|i| e.subscriptions[i].id == grp.subscription)
                })
                .map(|(i, grp)| {
                    (
                        if self.subscription.is_some() {
                            grp.name.clone()
                        } else {
                            let sub_name = e
                                .subscriptions
                                .iter()
                                .find(|sub| sub.id == grp.subscription)
                                .map_or(&grp.subscription, |sub| &sub.name);
                            format!("{} · {}", grp.name, sub_name)
                        },
                        Some(i),
                        self.group == Some(i),
                    )
                }),
        );
        let sub_label = format!(
            "{}: {}",
            w.common.columns.subscription,
            self.subscription
                .and_then(|i| e.subscriptions.get(i))
                .map_or(t.scope_any.as_str(), |s| s.name.as_str())
        );
        let group_label = format!(
            "{}: {}",
            w.common.columns.resource_group,
            self.group
                .and_then(|i| e.groups.get(i))
                .map_or(t.scope_any.as_str(), |grp| grp.name.as_str())
        );
        let scoped = self.subscription.is_some() || self.group.is_some();

        // 1. Clean IDE-style top bar: segmented format switcher + scope + Export CTA.
        let toolbar = h_flex()
            .flex_none()
            .h_12()
            .px_4()
            .gap_3()
            .items_center()
            .bg(p.panel)
            .border_b_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .p_0p5()
                    .gap_0p5()
                    .rounded_lg()
                    .bg(p.canvas)
                    .border_1()
                    .border_color(p.line)
                    .child(self.format_segment("iac-tab-bicep", IacFormat::Bicep, "iac-bicep", cx))
                    .child(self.format_segment(
                        "iac-tab-terraform",
                        IacFormat::Terraform,
                        "iac-terraform",
                        cx,
                    ))
                    .child(self.format_segment("iac-tab-azcli", IacFormat::Azcli, "iac-azcli", cx)),
            )
            .child(div().h_5().w_px().bg(p.line))
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(picker(
                        choice("iac-sub", self.subscription.is_some(), cx)
                            .small()
                            .label(sub_label),
                        subs,
                        cx.processor(|s, v, _, cx| {
                            s.subscription = v;
                            s.group = None;
                            s.status = None;
                            s.copied = false;
                            s.rebuild();
                            cx.notify();
                        }),
                    ))
                    .child(picker(
                        choice("iac-group", self.group.is_some(), cx)
                            .small()
                            .label(group_label),
                        groups,
                        cx.processor(|s, v, _, cx| {
                            s.group = v;
                            if let Some(i) = v {
                                s.subscription = s
                                    .estate
                                    .subscriptions
                                    .iter()
                                    .position(|sub| sub.id == s.estate.groups[i].subscription);
                            }
                            s.status = None;
                            s.copied = false;
                            s.rebuild();
                            cx.notify();
                        }),
                    ))
                    .when(scoped, |bar| {
                        bar.child(
                            Button::new("iac-reset-scope")
                                .ghost()
                                .small()
                                .label(t.scope_reset.clone())
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.subscription = None;
                                    s.group = None;
                                    s.status = None;
                                    s.copied = false;
                                    s.rebuild();
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(div().flex_1())
            .child(
                primary("iac-export-folder")
                    .small()
                    .icon(Icon::new(IconName::Download).small())
                    .label(g.export_action.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.export_to_folder(win, cx))),
            );

        let mut root_files = Vec::new();
        let mut group_files = Vec::new();
        for (ix, file) in self.bundle.files.iter().enumerate() {
            if is_group_file(self.format, &file.path) {
                group_files.push((ix, file));
            } else {
                root_files.push((ix, file));
            }
        }

        let group_section_title = match self.format {
            IacFormat::Bicep | IacFormat::All => "modules/",
            IacFormat::Terraform | IacFormat::Azcli => &w.common.columns.resource_group,
        };

        let render_file_row = |ix: usize, file: &iac::GeneratedFile, indented: bool| {
            let active = ix == self.selected_file;
            let line_total = file.content.lines().count();
            let display = file
                .path
                .rsplit_once('/')
                .map_or(file.path.as_str(), |(_, name)| name);
            Button::new(("iac-file", ix))
                .ghost()
                .small()
                .w_full()
                .h_7()
                .pl(if indented { px(20.) } else { px(8.) })
                .pr_2()
                .justify_start()
                .toggled(active)
                .when(active, |b| b.bg(p.selected))
                .tooltip(file.path.clone())
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(iac_icon(self.format))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(mono.clone())
                                .text_xs()
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if active { p.text } else { p.secondary })
                                .child(display.to_owned()),
                        )
                        .child(
                            div()
                                .rounded_sm()
                                .px_1()
                                .bg(if active { p.panel } else { p.track })
                                .text_xs()
                                .text_color(p.secondary)
                                .child(line_total.to_string()),
                        ),
                )
                .on_click(cx.listener(move |s, _, _, cx| s.select_file(ix, cx)))
        };

        // 2. Grouped IDE file explorer with summary footer.
        let file_tree = v_flex()
            .w(rems(17.5))
            .flex_none()
            .min_h_0()
            .bg(p.panel)
            .border_r_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .flex_none()
                    .h_10()
                    .px_3()
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(p.line)
                    .child(caption(&g.export_iac_title, cx))
                    .child(count(self.bundle.files.len(), cx)),
            )
            .child(
                div()
                    .id("iac-file-list")
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&self.file_scroll)
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .p_2()
                            .gap_0p5()
                            .children(
                                root_files
                                    .into_iter()
                                    .map(|(ix, file)| render_file_row(ix, file, false)),
                            )
                            .when(!group_files.is_empty(), |list| {
                                list.child(
                                    h_flex()
                                        .px_2()
                                        .pt_3()
                                        .pb_1()
                                        .gap_1p5()
                                        .items_center()
                                        .child(
                                            Icon::new(IconName::FolderOpen)
                                                .small()
                                                .text_color(p.secondary),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.secondary)
                                                .truncate()
                                                .child(group_section_title.to_owned()),
                                        ),
                                )
                                .children(
                                    group_files
                                        .into_iter()
                                        .map(|(ix, file)| render_file_row(ix, file, true)),
                                )
                            }),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .h_7()
                    .px_3()
                    .items_center()
                    .justify_between()
                    .bg(p.canvas)
                    .border_t_1()
                    .border_color(p.line)
                    .text_xs()
                    .text_color(p.secondary)
                    .child(format!("{} resources", self.bundle.total_resources))
                    .when(self.bundle.fallback_resources > 0, |row| {
                        row.child(format!(
                            "{} native · {} fallback",
                            self.bundle.native_resources, self.bundle.fallback_resources
                        ))
                    }),
            );

        let current_path = self
            .bundle
            .files
            .get(self.selected_file)
            .map_or("", |f| f.path.as_str())
            .to_owned();
        let line_count = self.lines.len();
        let format = self.format;
        let show_close = self.open_tabs.len() > 1;

        // 3. Multi-tab IDE editor strip with top accent bar on active tab.
        let tab_bar = h_flex()
            .flex_none()
            .h_9()
            .w_full()
            .items_stretch()
            .bg(p.panel)
            .border_b_1()
            .border_color(p.line)
            .children(self.open_tabs.iter().copied().filter_map(|tab_ix| {
                let file = self.bundle.files.get(tab_ix)?;
                let active = tab_ix == self.selected_file;
                let name = file
                    .path
                    .rsplit_once('/')
                    .map_or(file.path.as_str(), |(_, n)| n)
                    .to_owned();
                Some(
                    v_flex()
                        .id(("iac-editor-tab", tab_ix))
                        .h_full()
                        .flex_none()
                        .bg(if active { p.canvas } else { p.panel })
                        .border_r_1()
                        .border_color(p.line)
                        .cursor_pointer()
                        .hover(|t| t.bg(if active { p.canvas } else { p.hover }))
                        .on_click(cx.listener(move |s, _, _, cx| s.select_file(tab_ix, cx)))
                        .child(div().h(px(2.)).w_full().bg(if active {
                            p.accent
                        } else {
                            gpui_kit::transparent_black()
                        }))
                        .child(
                            h_flex()
                                .flex_1()
                                .px_3()
                                .gap_1p5()
                                .items_center()
                                .child(iac_icon(self.format))
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_xs()
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if active { p.text } else { p.secondary })
                                        .child(name),
                                )
                                .when(show_close, |row| {
                                    row.child(
                                        Button::new(("iac-tab-close", tab_ix))
                                            .ghost()
                                            .xsmall()
                                            .icon(
                                                Icon::new(IconName::X)
                                                    .xsmall()
                                                    .text_color(p.secondary),
                                            )
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                cx.stop_propagation();
                                                s.close_tab(tab_ix, cx);
                                            })),
                                    )
                                }),
                        ),
                )
            }))
            .child(div().flex_1());

        // 3b. VS Code-style breadcrumb bar + Copy button.
        let breadcrumb_parts: Vec<String> = current_path.split('/').map(str::to_owned).collect();
        let breadcrumb_len = breadcrumb_parts.len();
        let code_header = h_flex()
            .flex_none()
            .h_8()
            .px_3()
            .gap_2()
            .items_center()
            .bg(p.canvas)
            .border_b_1()
            .border_color(p.line)
            .child(h_flex().flex_1().min_w_0().gap_1().items_center().children(
                breadcrumb_parts.into_iter().enumerate().map(|(i, part)| {
                    let is_last = i + 1 == breadcrumb_len;
                    h_flex()
                        .gap_1()
                        .items_center()
                        .when(i > 0, |r| {
                            r.child(
                                Icon::new(IconName::ChevronRight)
                                    .xsmall()
                                    .text_color(p.secondary),
                            )
                        })
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .font_weight(if is_last {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_last { p.text } else { p.secondary })
                                .child(part),
                        )
                }),
            ))
            .when_some(self.status.as_ref(), |row, msg| {
                row.child(
                    div()
                        .text_xs()
                        .text_color(p.success)
                        .truncate()
                        .child(msg.clone()),
                )
            })
            .child(
                Button::new("iac-copy-file")
                    .ghost()
                    .xsmall()
                    .icon(
                        Icon::new(if self.copied {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .small()
                        .text_color(if self.copied {
                            p.success
                        } else {
                            p.secondary
                        }),
                    )
                    .label(g.copy.clone())
                    .on_click(cx.listener(|s, _, _, cx| s.copy_current_file(cx))),
            );

        // 4. Breathable virtualised code canvas (24px line height, clean gutter).
        let code_body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .bg(p.canvas)
            .py_2()
            .child(
                uniform_list(
                    "iac-code-lines",
                    line_count,
                    cx.processor(move |s, range: Range<usize>, _, cx| {
                        let p = palette(cx);
                        let mono = cx.theme().mono_font_family.clone();
                        range
                            .map(|ix| {
                                let line = s.lines.get(ix).map_or("", String::as_str);
                                let selected = s.selected_line == Some(ix);
                                let spans = highlight_line(format, line, p);
                                let text: AnyElement = if line.is_empty() {
                                    " ".into_any_element()
                                } else if spans.is_empty() {
                                    line.to_owned().into_any_element()
                                } else {
                                    StyledText::new(line.to_owned())
                                        .with_highlights(spans)
                                        .into_any_element()
                                };
                                h_flex()
                                    .id(("iac-line", ix))
                                    .w_full()
                                    .h_6()
                                    .items_center()
                                    .when(selected, |row| row.bg(p.selected))
                                    .hover(|row| row.bg(p.hover))
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.selected_line = Some(ix);
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .w(rems(3.75))
                                            .flex_none()
                                            .h_full()
                                            .pr_4()
                                            .flex()
                                            .items_center()
                                            .justify_end()
                                            .font_family(mono.clone())
                                            .text_xs()
                                            .text_color(if selected {
                                                p.accent
                                            } else {
                                                p.secondary.opacity(0.6)
                                            })
                                            .child((ix + 1).to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .pr_6()
                                            .font_family(mono.clone())
                                            .text_xs()
                                            .text_color(p.text)
                                            .whitespace_nowrap()
                                            .child(text),
                                    )
                            })
                            .collect()
                    }),
                )
                .size_full()
                .track_scroll(&self.code_scroll),
            );

        // 5. Crisp IDE status bar at the bottom of the editor.
        let notes_tooltip = self.bundle.notes.join("\n");
        let editor_status = h_flex()
            .flex_none()
            .h_7()
            .px_3()
            .gap_3()
            .items_center()
            .bg(p.panel)
            .border_t_1()
            .border_color(p.line)
            .text_xs()
            .text_color(p.secondary)
            .child(self.language_name())
            .child("·")
            .child(match self.selected_line {
                Some(ln) => format!("Ln {} of {line_count}", ln + 1),
                None => format!("{line_count} lines"),
            })
            .child(div().flex_1())
            .when(!self.todo_lines.is_empty(), |bar| {
                let n = self.todo_lines.len();
                bar.child(
                    Button::new("iac-next-todo")
                        .ghost()
                        .xsmall()
                        .icon(
                            Icon::new(IconName::TriangleAlert)
                                .small()
                                .text_color(p.warning),
                        )
                        .label(format!("{n} TODO"))
                        .on_click(cx.listener(|s, _, _, cx| s.jump_next_todo(cx))),
                )
            })
            .when(!self.bundle.notes.is_empty(), |bar| {
                bar.child(
                    h_flex()
                        .id("iac-notes-badge")
                        .gap_1p5()
                        .items_center()
                        .text_color(p.warning)
                        .tooltip(move |win, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(notes_tooltip.clone())
                                .build(win, cx)
                        })
                        .child(
                            Icon::new(IconName::TriangleAlert)
                                .small()
                                .text_color(p.warning),
                        )
                        .child(
                            div()
                                .max_w(rems(32.))
                                .truncate()
                                .child(self.bundle.notes[0].clone()),
                        ),
                )
            });

        let editor = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas)
            .child(tab_bar)
            .child(code_header)
            .child(code_body)
            .child(editor_status);

        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas)
            .child(toolbar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(file_tree)
                    .child(editor),
            )
    }
}

fn highlight_line(
    format: IacFormat,
    line: &str,
    p: crate::theme::Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    match format {
        IacFormat::Bicep | IacFormat::All => highlight_bicep_line(line, p),
        IacFormat::Terraform => highlight_hcl_line(line, p),
        IacFormat::Azcli => highlight_bash_line(line, p),
    }
}

fn style_comment(comment: &str, p: crate::theme::Palette) -> HighlightStyle {
    let is_todo = comment.contains("TODO");
    HighlightStyle {
        color: Some(if is_todo { p.warning } else { p.secondary }),
        font_style: Some(FontStyle::Italic),
        font_weight: is_todo.then_some(FontWeight::MEDIUM),
        ..Default::default()
    }
}

fn style_keyword(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.governance),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    }
}

fn style_string(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.success),
        ..Default::default()
    }
}

fn style_key(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.accent),
        ..Default::default()
    }
}

fn style_number(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.warning),
        ..Default::default()
    }
}

fn style_punct(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.secondary),
        ..Default::default()
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn scan_quoted(line: &str, start: usize, quote: u8) -> usize {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        if bytes[i] == b'\\' && quote == b'"' {
            i += 1;
            if i < len {
                i += line[i..].chars().next().map_or(1, char::len_utf8);
            }
        } else if bytes[i] == quote {
            i += 1;
            break;
        } else {
            i += 1;
        }
    }
    i
}

fn highlight_bicep_line(
    line: &str,
    p: crate::theme::Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    const KEYWORDS: &[&str] = &[
        "targetScope",
        "param",
        "var",
        "resource",
        "module",
        "output",
        "existing",
        "using",
        "true",
        "false",
        "null",
        "for",
        "in",
        "if",
    ];
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            out.push((i..len, style_comment(&line[i..], p)));
            break;
        } else if b == b'\'' {
            let end = scan_quoted(line, i, b'\'');
            out.push((i..end, style_string(p)));
            i = end;
        } else if b == b'@' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((start..i, style_number(p)));
        } else if matches!(b, b'{' | b'}' | b'[' | b']' | b':' | b'=' | b',') {
            out.push((i..i + 1, style_punct(p)));
            i += 1;
        } else if b.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            out.push((start..i, style_number(p)));
        } else if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let mut peek = i;
            while peek < len && bytes[peek].is_ascii_whitespace() {
                peek += 1;
            }
            if KEYWORDS.contains(&word) {
                out.push((start..i, style_keyword(p)));
            } else if peek < len && bytes[peek] == b':' {
                out.push((start..i, style_key(p)));
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

fn highlight_hcl_line(line: &str, p: crate::theme::Palette) -> Vec<(Range<usize>, HighlightStyle)> {
    const KEYWORDS: &[&str] = &[
        "terraform",
        "required_providers",
        "required_version",
        "provider",
        "resource",
        "variable",
        "locals",
        "output",
        "import",
        "data",
        "module",
        "true",
        "false",
        "null",
    ];
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'#' || (b == b'/' && i + 1 < len && bytes[i + 1] == b'/') {
            out.push((i..len, style_comment(&line[i..], p)));
            break;
        } else if b == b'"' {
            let end = scan_quoted(line, i, b'"');
            out.push((i..end, style_string(p)));
            i = end;
        } else if matches!(b, b'{' | b'}' | b'[' | b']' | b'=' | b',') {
            out.push((i..i + 1, style_punct(p)));
            i += 1;
        } else if b.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            out.push((start..i, style_number(p)));
        } else if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &line[start..i];
            let mut peek = i;
            while peek < len && bytes[peek].is_ascii_whitespace() {
                peek += 1;
            }
            if KEYWORDS.contains(&word) {
                out.push((start..i, style_keyword(p)));
            } else if peek < len && bytes[peek] == b'=' && bytes.get(peek + 1) != Some(&b'=') {
                out.push((start..i, style_key(p)));
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

fn highlight_bash_line(
    line: &str,
    p: crate::theme::Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    const KEYWORDS: &[&str] = &["az", "set", "export", "source", "echo", "if", "then", "fi"];
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            out.push((i..len, style_comment(&line[i..], p)));
            break;
        } else if b == b'\'' || b == b'"' {
            let end = scan_quoted(line, i, b);
            out.push((i..end, style_string(p)));
            i = end;
        } else if b == b'$' {
            let start = i;
            i += 1;
            if i < len && bytes[i] == b'{' {
                while i < len && bytes[i] != b'}' {
                    i += 1;
                }
                if i < len {
                    i += 1;
                }
            } else {
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            out.push((start..i, style_number(p)));
        } else if b == b'\\' && i + 1 == len {
            out.push((i..len, style_punct(p)));
            break;
        } else if b == b'-' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let start = i;
            while i < len && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((start..i, style_key(p)));
        } else if is_ident_start(b) && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let start = i;
            i += 1;
            while i < len && is_ident_char(bytes[i]) {
                i += 1;
            }
            if KEYWORDS.contains(&&line[start..i]) {
                out.push((start..i, style_keyword(p)));
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn unit_iac_highlighters_classify_bicep_hcl_and_bash_tokens() {
        let p = crate::theme::Palette::read(true).expect("embedded dark palette");

        let bicep = "resource vnet 'Microsoft.Network/virtualNetworks@2024-01-01' = { // net";
        let b_spans = highlight_bicep_line(bicep, p);
        assert!(
            b_spans
                .iter()
                .any(|(r, s)| &bicep[r.clone()] == "resource" && s.color == Some(p.governance))
        );
        assert!(b_spans.iter().any(|(r, s)| &bicep[r.clone()]
            == "'Microsoft.Network/virtualNetworks@2024-01-01'"
            && s.color == Some(p.success)));
        assert!(
            b_spans
                .iter()
                .any(|(r, s)| &bicep[r.clone()] == "// net" && s.color == Some(p.secondary))
        );

        let todo = "  // TODO: supply admin password";
        let t_spans = highlight_bicep_line(todo, p);
        assert!(t_spans.iter().any(
            |(r, s)| &todo[r.clone()] == "// TODO: supply admin password"
                && s.color == Some(p.warning)
        ));

        let hcl = "  location = \"uksouth\" # region";
        let h_spans = highlight_hcl_line(hcl, p);
        assert!(
            h_spans
                .iter()
                .any(|(r, s)| &hcl[r.clone()] == "location" && s.color == Some(p.accent))
        );
        assert!(
            h_spans
                .iter()
                .any(|(r, s)| &hcl[r.clone()] == "\"uksouth\"" && s.color == Some(p.success))
        );
        assert!(
            h_spans
                .iter()
                .any(|(r, s)| &hcl[r.clone()] == "# region" && s.color == Some(p.secondary))
        );

        let bash = "az group create --name 'rg-app' --location $LOC";
        let s_spans = highlight_bash_line(bash, p);
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "az" && s.color == Some(p.governance))
        );
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "--name" && s.color == Some(p.accent))
        );
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "'rg-app'" && s.color == Some(p.success))
        );
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "$LOC" && s.color == Some(p.warning))
        );
    }
}
