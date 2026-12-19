use super::*;
use azdocs::{cloud::Cloud, config::TenantProfile};
use serde_json::Value;

const BRAND: &[&str] = &[
    "company",
    "title",
    "subtitle",
    "primary_color",
    "accent_color",
    "logo",
    "page_size",
    "margin",
    "footer",
    "theme",
    "labels",
    "font_family",
    "mono_family",
    "font_dir",
];
const CONNECTION: &[&str] = &[
    "reference",
    "name",
    "tenant_id",
    "client_id",
    "secret_env",
    "new_secret",
];
const AUDIT: &[&str] = &["subscriptions", "concurrency", "required_tags"];
fn list(s: &str) -> Vec<String> {
    s.split([',', '\n'])
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}

// Only SettingsValues is secret-free. Never serialise the raw document or draft inputs.
fn diagnostics(
    doc: &ConfigDocument,
    database: Option<&std::path::Path>,
    tenant: &str,
) -> serde_json::Result<Vec<u8>> {
    serde_json::to_vec_pretty(&serde_json::json!({
        "databasePath": database,
        "activeTenantId":tenant,
        "settings":{"path":doc.source.clone().unwrap_or_else(azdocs::config::default_config_path),
            "revision":doc.revision,"values":doc.values,"legacy":doc.has_legacy(),
            "legacyTenantId":doc.legacy_auth.tenant_id,"legacyClientId":doc.legacy_auth.client_id,
            "error":null,"check":null}
    }))
}

pub(super) enum Pending {
    Tenant(Option<String>),
    Pane(Pane),
    Load(PathBuf),
}

impl Tools {
    pub(in crate::shell) fn dirty(&self, cx: &App) -> bool {
        self.initial
            .iter()
            .any(|(key, value)| self.inputs[key].read(cx).value().as_ref() != value)
    }

    pub(super) fn request(&mut self, action: Pending, win: &mut Window, cx: &mut Context<Self>) {
        if self.dirty(cx) {
            self.pending = Some(action);
            cx.notify();
        } else {
            self.apply(action, win, cx);
        }
    }

    fn apply(&mut self, action: Pending, win: &mut Window, cx: &mut Context<Self>) {
        self.pending = None;
        self.removing = false;
        if !self.running() {
            self.feedback.clear();
        }
        match action {
            Pending::Tenant(id) => {
                self.adding = id.is_none();
                self.tenant = id;
                self.populate(win, cx);
            }
            Pending::Pane(pane) => {
                self.pane = pane;
                if pane == Pane::Websites && !self.running() {
                    self.load_sites(win, cx);
                }
            }
            Pending::Load(path) => self.load(Some(path), win, cx),
        }
        cx.notify();
    }

    fn export_settings(&self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.document.clone() else {
            return;
        };
        let ask = cx.prompt_for_new_path(
            std::path::Path::new("."),
            Some("azdocs-settings-redacted.json"),
        );
        let estate = self.estate.clone();
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(path))) = ask.await {
                let _ = this.update_in(cx, |s, win, cx| {
                    s.run(
                        words(cx).desktop.settings.editor["export"].clone(),
                        Job::Save,
                        win,
                        cx,
                        move |w, _, _| {
                            let bytes = diagnostics(
                                &doc,
                                estate.path.as_deref(),
                                &estate.snapshot().tenant,
                            )?;
                            azdocs::config::document::atomic_write(&path, &bytes)?;
                            Ok(Outcome::Message(
                                w.desktop.settings.editor["exported"].clone(),
                            ))
                        },
                    );
                });
            }
        })
        .detach();
    }

    pub(super) fn populate(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.document else { return };
        let v = &doc.values;
        self.pending = None;
        let mut inputs = BTreeMap::new();
        let mut initial = BTreeMap::new();
        let profile = self
            .tenant
            .as_ref()
            .and_then(|r| v.tenants.get(r))
            .cloned()
            .unwrap_or_default();
        let mut add = |key, value: String| {
            // The credential field always starts empty. Never copy the draft secret.
            initial.insert(key, value.clone());
            let input = cx.new(|cx| InputState::new(win, cx).default_value(value));
            if key == "new_secret" {
                input.update(cx, |i, cx| i.set_masked(true, win, cx));
            }
            inputs.insert(key, input);
        };
        add("reference", self.tenant.clone().unwrap_or_default());
        add("name", profile.name);
        add("tenant_id", profile.tenant_id);
        add("client_id", profile.client_id);
        add("secret_env", profile.secret_env.unwrap_or_default());
        add("new_secret", String::new());
        let branding = serde_json::to_value(&v.branding).unwrap_or_default();
        for &key in BRAND {
            add(key, branding[key].as_str().unwrap_or_default().to_owned());
        }
        add("subscriptions", v.collect.subscriptions.join(", "));
        add("concurrency", v.collect.concurrency.to_string());
        add("required_tags", v.audit.required_tags.join(", "));
        add("db_path", v.storage.db_path.display().to_string());
        add(
            "tenant_subscriptions",
            profile.collect.subscriptions.unwrap_or_default().join(", "),
        );
        add(
            "tenant_concurrency",
            profile
                .collect
                .concurrency
                .map(|v| v.to_string())
                .unwrap_or_default(),
        );
        add(
            "tenant_required_tags",
            profile.audit.required_tags.unwrap_or_default().join(", "),
        );
        add("cloud", v.cloud.as_str().into());
        add(
            "tenant_cloud",
            profile
                .cloud
                .map(|c| c.as_str().to_owned())
                .unwrap_or_default(),
        );
        add(
            "default_tenant",
            v.default_tenant.clone().unwrap_or_default(),
        );
        let overrides = serde_json::to_value(profile.branding).unwrap_or_default();
        for &key in BRAND {
            let id = match key {
                "company" => "tenant_company",
                "title" => "tenant_title",
                "theme" => "tenant_theme",
                "logo" => "tenant_logo",
                _ => continue,
            };
            add(id, overrides[key].as_str().unwrap_or_default().to_owned());
        }
        self.initial = initial;
        self.inputs = inputs;
        let branding = doc
            .for_snapshot(&self.estate.snapshot().tenant)
            .map(|c| c.branding)
            .unwrap_or_else(|_| v.branding.clone());
        self.configured = branding.theme.clone();
        self.themes = specimen::Specimen::load(&branding);
    }
    fn form(&self, keys: &[&'static str], cx: &Context<Self>) -> Div {
        let editor = &words(cx).desktop.settings.editor;
        v_flex().gap_3().children(keys.iter().map(|&key| {
            let plain = key
                .strip_prefix("tenant_")
                .filter(|v| *v != "id")
                .unwrap_or(key);
            let label = editor
                .get(plain)
                .or_else(|| editor.get(&format!("field_{plain}")))
                .map(String::as_str)
                .unwrap_or(plain);
            let mut row = h_flex()
                .gap_4()
                .child(div().w(relative(0.35)).child(label.to_owned()));
            if plain == "cloud" {
                let value = self.inputs[key].read(cx).value().to_string();
                let names = &words(cx).desktop.settings.cloud_options;
                let mut opts = vec![];
                if key == "tenant_cloud" {
                    opts.push((editor["inherited"].clone(), String::new(), value.is_empty()));
                }
                opts.extend(
                    [Cloud::Public, Cloud::UsGov, Cloud::China]
                        .into_iter()
                        .map(|c| {
                            (
                                names[c.as_str()].clone(),
                                c.as_str().to_owned(),
                                value == c.as_str(),
                            )
                        }),
                );
                let label = names.get(&value).unwrap_or(&editor["inherited"]).clone();
                row = row.child(picker(
                    Button::new(key).label(label),
                    opts,
                    cx.processor(move |s, v, win, cx| {
                        s.inputs[key].update(cx, |input, cx| input.set_value(v, win, cx));
                        cx.notify();
                    }),
                ));
            } else if key == "reference" && self.tenant.is_some() && !self.adding {
                row = row.child(self.tenant.clone().unwrap_or_default());
            } else {
                row = row.child(
                    div().flex_1().child(
                        Input::new(&self.inputs[key])
                            .id(key)
                            .aria_label(label.to_owned()),
                    ),
                );
            }
            row
        }))
    }
    fn submit(&mut self, test: bool, win: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.document.clone() else {
            return;
        };
        let a = &words(cx).desktop.settings.editor;
        let text = |key: &str| self.inputs[key].read(cx).value().trim().to_string();
        let optional = |key: &str| {
            let v = text(key);
            (!v.is_empty()).then_some(v)
        };
        let mut values = doc.values.clone();
        let mut secrets = BTreeMap::new();
        let reference = text("reference");
        let result = (|| -> anyhow::Result<()> {
            if self.pane == Pane::Connection {
                if (self.adding || self.tenant.is_none()) && values.tenants.contains_key(&reference)
                {
                    anyhow::bail!("{}", a["duplicate_reference"]);
                }
                if self.removing {
                    values.tenants.remove(&reference);
                    if values.default_tenant.as_ref() == Some(&reference) {
                        values.default_tenant = None;
                    }
                    return Ok(());
                }
                let p = values
                    .tenants
                    .entry(reference.clone())
                    .or_insert_with(TenantProfile::default);
                if p.tenant_id != text("tenant_id") || p.client_id != text("client_id") {
                    p.secret_ref = None;
                }
                p.name = text("name");
                p.tenant_id = text("tenant_id");
                p.client_id = text("client_id");
                p.secret_env = optional("secret_env");
                if p.secret_env.is_some() {
                    p.secret_ref = None;
                }
                let secret = self.inputs["new_secret"].read(cx).value().to_string();
                if !secret.is_empty() {
                    secrets.insert(reference.clone(), secret);
                    p.secret_env = None;
                }
                p.collect.subscriptions = optional("tenant_subscriptions").map(|s| list(&s));
                p.collect.concurrency = optional("tenant_concurrency")
                    .map(|s| azdocs::config::document::parse_concurrency(&s))
                    .transpose()
                    .map_err(anyhow::Error::msg)?;
                p.audit.required_tags = optional("tenant_required_tags").map(|s| list(&s));
                p.cloud = optional("tenant_cloud")
                    .map(|s| serde_json::from_value(Value::String(s)))
                    .transpose()?;
                p.branding.company = optional("tenant_company");
                p.branding.title = optional("tenant_title");
                p.branding.theme = optional("tenant_theme");
                p.branding.logo = optional("tenant_logo").map(Into::into);
                values.default_tenant = optional("default_tenant");
                if values.tenants.len() == 1 {
                    values.default_tenant = Some(reference.clone());
                }
            } else {
                values.collect.subscriptions = list(&text("subscriptions"));
                values.collect.concurrency =
                    azdocs::config::document::parse_concurrency(&text("concurrency"))
                        .map_err(anyhow::Error::msg)?;
                values.audit.required_tags = list(&text("required_tags"));
                values.cloud = serde_json::from_value(Value::String(text("cloud")))?;
                values.storage.db_path = text("db_path").into();
                let mut brand = serde_json::to_value(&values.branding)?;
                for &k in BRAND {
                    brand[k] = if matches!(k, "logo" | "font_dir") && text(k).is_empty() {
                        Value::Null
                    } else {
                        Value::String(text(k))
                    };
                }
                values.branding = serde_json::from_value(brand)?;
            }
            values.validate()?;
            Ok(())
        })();
        if let Err(err) = result {
            self.feedback = err.to_string();
            self.error = true;
            cx.notify();
            return;
        }
        let title = if test { &a["testing"] } else { &a["saving"] }.clone();
        self.run(
            title,
            if test { Job::Read } else { Job::Save },
            win,
            cx,
            move |w, _, _| {
                if test {
                    let mut config = values.resolved(Some(&reference))?;
                    if let Some(secret) = secrets.remove(&reference) {
                        config.auth.client_secret = Some(secret);
                        config.auth.secret_env = None;
                        config.auth.secret_ref = None;
                    }
                    jobs::check(config, &w)
                } else {
                    jobs::save(&doc, values, secrets, false)
                }
            },
        );
    }
    fn select_tenant(&self, cx: &Context<Self>) -> Div {
        let a = &words(cx).desktop.settings.editor;
        let Some(doc) = &self.document else {
            return div();
        };
        let opts = doc
            .values
            .tenants
            .iter()
            .map(|(k, p)| (p.name.clone(), k.clone(), Some(k) == self.tenant.as_ref()))
            .collect::<Vec<_>>();
        let title = opts
            .iter()
            .find(|v| v.2)
            .map(|v| v.0.clone())
            .unwrap_or_else(|| a["select_tenant"].clone());
        h_flex()
            .gap_2()
            .when(!opts.is_empty(), |v| {
                v.child(picker(
                    Button::new("tenant").label(title).disabled(self.running()),
                    opts,
                    cx.processor(|s, id, win, cx| {
                        if s.tenant.as_ref() != Some(&id) {
                            s.request(Pending::Tenant(Some(id)), win, cx);
                        }
                    }),
                ))
            })
            .when(self.pane == Pane::Connection, |v| {
                v.child(
                    Button::new("add-tenant")
                        .disabled(self.running())
                        .label(a["add_tenant"].clone())
                        .on_click(cx.listener(|s, _, win, cx| {
                            s.request(Pending::Tenant(None), win, cx);
                        })),
                )
            })
    }
    pub(super) fn settings(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let t = &d.settings;
        let a = &t.editor;
        let mut side = v_flex().w(rems(16.)).bg(p.canvas).gap_2().p_4();
        for (pane, name, icon) in [
            (Pane::Appearance, &t.appearance, IconName::Monitor),
            (Pane::Connection, &a["tenants"], IconName::KeyRound),
            (Pane::Defaults, &a["defaults"], IconName::Settings),
            (Pane::Collection, &d.shell.collect, IconName::RefreshCw),
            (Pane::Websites, &w.common.websites.title, IconName::Globe),
        ] {
            side = side.child(
                choice(("pane", pane as usize), self.pane == pane, cx)
                    .w_full()
                    .justify_start()
                    .icon(Icon::new(icon))
                    .label(name.clone())
                    .on_click(cx.listener(move |s, _, win, cx| {
                        if s.pane != pane {
                            s.request(Pending::Pane(pane), win, cx);
                        }
                    })),
            );
        }
        let mut body = v_flex().gap_4().p_6().max_w(rems(58.)).child(
            h_flex()
                .gap_3()
                .child(
                    Button::new("load-config")
                        .ghost()
                        .label(a["load_config"].clone())
                        .disabled(self.running())
                        .on_click(cx.listener(|s, _, win, cx| s.choose(false, win, cx))),
                )
                .when_some(self.document.as_ref(), |v, doc| {
                    v.child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(
                                doc.source
                                    .clone()
                                    .unwrap_or_else(azdocs::config::default_config_path)
                                    .display()
                                    .to_string(),
                            ),
                    )
                }),
        );
        if self.pane == Pane::Appearance {
            let notify = self.activity.read(cx).notify;
            let current = self.owner.upgrade().map(|o| o.read(cx).appearance);
            body = body
                .child(caption(&t.appearance, cx))
                .child(h_flex().gap_3().children(
                    [Appearance::System, Appearance::Light, Appearance::Dark].map(|mode| {
                        let owner = self.owner.clone();
                        choice(mode.key(), current == Some(mode), cx)
                            .icon(Icon::new(match mode {
                                Appearance::System => IconName::Monitor,
                                Appearance::Light => IconName::Sun,
                                Appearance::Dark => IconName::Moon,
                            }))
                            .label(t.theme_options[mode.key()].clone())
                            .on_click(cx.listener(move |_, _, win, cx| {
                                let _ = owner.update(cx, |s, cx| s.appearance(mode, win, cx));
                                cx.notify();
                            }))
                    }),
                ))
                .child(
                    choice("motion", cx.reduce_motion(), cx)
                        .label(w.gpui.reduce_motion.clone())
                        .icon(Icon::new(if cx.reduce_motion() {
                            IconName::SquareCheck
                        } else {
                            IconName::Square
                        }))
                        .on_click(cx.listener(|_, _, _, cx| {
                            let reduced = !cx.reduce_motion();
                            cx.set_reduce_motion(reduced);
                            cx.notify();
                        })),
                )
                .child(
                    choice("job-notify", notify, cx)
                        .label(w.gpui.job_notify.clone())
                        .icon(Icon::new(if notify {
                            IconName::SquareCheck
                        } else {
                            IconName::Square
                        }))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.activity
                                .update(cx, |bar, cx| bar.toggle_notifications(cx));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(w.gpui.job_notify_hint.clone()),
                )
                .map(|v| {
                    #[cfg(feature = "dev-stats")]
                    let v = v.child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                Button::new("frame-stats")
                                    .label(w.gpui.frame_stats.clone())
                                    .on_click(|_, win, cx| {
                                        win.dispatch_action(Box::new(CycleStats), cx)
                                    }),
                            )
                            .child(
                                Button::new("reset-stats")
                                    .label(w.gpui.reset_frame_stats.clone())
                                    .on_click(|_, win, cx| {
                                        win.dispatch_action(Box::new(ResetStats), cx)
                                    }),
                            ),
                    );
                    v
                })
                .child(
                    Button::new("show-jobs")
                        .label(w.gpui.job_details.clone())
                        .disabled(self.activity.read(cx).empty())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.activity.update(cx, |bar, cx| bar.show_history(cx))
                        })),
                )
                .child(caption(&t.store, cx))
                .child(self.estate.path.as_ref().map_or_else(
                    || d.shell.preview_badge.clone(),
                    |v| v.display().to_string(),
                ))
                .child(
                    Button::new("open-store")
                        .label(t.open_another.clone())
                        .on_click(|_, win, cx| win.dispatch_action(Box::new(OpenData), cx)),
                )
                .child(
                    Button::new("diagnostics")
                        .label(a["export"].clone())
                        .disabled(self.document.is_none() || self.running())
                        .on_click(cx.listener(|s, _, win, cx| s.export_settings(win, cx))),
                )
                .child(caption(&t.shortcuts, cx));
            for (ix, r) in ROUTES.iter().enumerate() {
                body = body.child(
                    h_flex()
                        .justify_between()
                        .child(r.item(cx).0.to_owned())
                        .child(format!(
                            "{}{}",
                            if cfg!(target_os = "macos") {
                                &d.shortcuts.mod_mac
                            } else {
                                &d.shortcuts.mod_other
                            },
                            if ix == 9 {
                                ",".to_owned()
                            } else {
                                (ix + 1).to_string()
                            }
                        )),
                );
            }
        } else if self.pane == Pane::Websites {
            body = body.child(self.websites(cx));
        } else if let Some(doc) = &self.document {
            if doc.has_legacy() {
                body = body.child(a["legacy_detail"].clone()).child(
                    Button::new("migrate")
                        .label(a["migrate"].clone())
                        .on_click(cx.listener(|s, _, win, cx| {
                            let Some(doc) = s.document.clone() else {
                                return;
                            };
                            s.run(
                                words(cx).desktop.settings.editor["saving"].clone(),
                                Job::Save,
                                win,
                                cx,
                                move |w, _, _| {
                                    let (values, secrets) = doc.migration(
                                        "default",
                                        &w.desktop.settings.editor["tenant"],
                                    )?;
                                    jobs::save(&doc, values, secrets, true)
                                },
                            );
                        })),
                );
            } else if self.pane == Pane::Collection {
                body = body
                    .child(self.select_tenant(cx))
                    .child(w.gpui.collect_detail.clone());
                if let Ok(config) = doc.resolve(self.tenant.as_deref()) {
                    body = body.child(field(
                        &t.database,
                        &config.storage.db_path.display().to_string(),
                        cx,
                    ));
                }
                body = body
                    .child(
                        choice("auto-capture", self.auto_capture, cx)
                            .label(w.gpui.capture_after.clone())
                            .icon(Icon::new(if self.auto_capture {
                                IconName::SquareCheck
                            } else {
                                IconName::Square
                            }))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.auto_capture ^= true;
                                cx.notify();
                            })),
                    )
                    .child(
                        primary("start-collection")
                            .disabled(self.running() || self.tenant.is_none())
                            .label(d.shell.collect.clone())
                            .on_click(cx.listener(|s, _, win, cx| {
                                let Some(doc) = s.document.clone() else {
                                    return;
                                };
                                let tenant = s.tenant.clone();
                                let auto = s.auto_capture;
                                s.run(
                                    words(cx).desktop.shell.preparing_collection.clone(),
                                    Job::Collection,
                                    win,
                                    cx,
                                    move |w, cancel, progress| {
                                        jobs::collect(
                                            doc.resolve(tenant.as_deref())?,
                                            &w,
                                            cancel,
                                            &progress,
                                            auto,
                                        )
                                    },
                                );
                            })),
                    );
            } else {
                let connection = self.pane == Pane::Connection;
                if connection {
                    body = body
                        .child(self.select_tenant(cx))
                        .child(self.form(CONNECTION, cx))
                        .child(self.form(&["tenant_cloud"], cx))
                        .child(a["env_detail"].clone())
                        .child(caption(&a["tenant_sections"], cx))
                        .child(self.form(
                            &[
                                "tenant_subscriptions",
                                "tenant_concurrency",
                                "tenant_required_tags",
                                "tenant_company",
                                "tenant_title",
                                "tenant_theme",
                                "tenant_logo",
                            ],
                            cx,
                        ));
                    let selected = self.tenant.as_ref().is_some_and(|k| {
                        self.inputs["default_tenant"].read(cx).value().as_ref() == k
                    });
                    body = body.child(
                        Button::new("default-tenant")
                            .ghost()
                            .label(a["default_tenant"].clone())
                            .icon(Icon::new(if selected {
                                IconName::SquareCheck
                            } else {
                                IconName::Square
                            }))
                            .on_click(cx.listener(|s, _, win, cx| {
                                let value = s.inputs["reference"].read(cx).value().to_string();
                                s.inputs["default_tenant"]
                                    .update(cx, |i, cx| i.set_value(value, win, cx));
                                cx.notify();
                            })),
                    );
                } else {
                    body = body
                        .child(caption(&a["database"], cx))
                        .child(self.form(&["db_path", "cloud"], cx))
                        .child(caption(&a["collection_audit"], cx))
                        .child(self.form(AUDIT, cx))
                        .child(a["list_hint"].clone())
                        .child(caption(&a["branding"], cx))
                        .child(self.form(BRAND, cx));
                }
                body = body.child(
                    h_flex()
                        .gap_3()
                        .child(
                            primary("save")
                                .disabled(self.running() || self.removing)
                                .label(a["save"].clone())
                                .on_click(cx.listener(|s, _, win, cx| s.submit(false, win, cx))),
                        )
                        .child(Button::new("discard").label(a["discard"].clone()).on_click(
                            cx.listener(|s, _, win, cx| {
                                s.removing = false;
                                s.populate(win, cx);
                                cx.notify();
                            }),
                        ))
                        .when(connection, |v| {
                            v.child(
                                Button::new("test")
                                    .disabled(self.running() || self.removing)
                                    .label(a["test"].clone())
                                    .on_click(cx.listener(|s, _, win, cx| s.submit(true, win, cx))),
                            )
                            .when(self.tenant.is_some(), |v| {
                                v.child(
                                    Button::new("remove")
                                        .ghost()
                                        .disabled(self.running())
                                        .label(
                                            a[if self.removing {
                                                "confirm_remove"
                                            } else {
                                                "remove_tenant"
                                            }]
                                            .clone(),
                                        )
                                        .on_click(cx.listener(|s, _, win, cx| {
                                            if s.removing {
                                                s.submit(false, win, cx)
                                            } else {
                                                s.removing = true;
                                                cx.notify();
                                            }
                                        })),
                                )
                            })
                        }),
                );
            }
        }
        if self.pending.is_some() {
            body = v_flex()
                .gap_3()
                .p_6()
                .child(caption(&a["leave_title"], cx))
                .child(a["leave_detail"].clone())
                .child(
                    h_flex()
                        .gap_2()
                        .child(primary("keep-editing").label(a["stay"].clone()).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.pending = None;
                                cx.notify();
                            }),
                        ))
                        .child(
                            Button::new("discard-and-switch")
                                .label(a["discard"].clone())
                                .on_click(cx.listener(|s, _, win, cx| {
                                    if let Some(pending) = s.pending.take() {
                                        s.populate(win, cx);
                                        s.apply(pending, win, cx);
                                    }
                                })),
                        ),
                );
        }
        h_flex().items_stretch().flex_1().child(side).child(
            div()
                .id(("settings", self.pane as usize))
                .flex_1()
                .bg(p.panel)
                .overflow_y_scrollbar()
                .child(reveal(("enter-pane", self.pane as usize), body)),
        )
    }
}

#[core::prelude::v1::test]
fn unit_diagnostics_omit_legacy_credentials_when_config_has_a_secret() {
    let doc =
        ConfigDocument::parse("[auth]\nclient_secret = 'synthetic-test-value'\n", None).unwrap();
    let bytes = diagnostics(&doc, None, "sample").unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("client_secret"));
    assert!(!text.contains("synthetic-test-value"));
}
