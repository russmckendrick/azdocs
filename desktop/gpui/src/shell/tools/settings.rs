use super::*;
use azdocs::{cloud::Cloud, config::TenantProfile};
use gpui_kit::component::{accordion::Accordion, slider::Slider, switch::Switch};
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
const CONNECTION: &[&str] = &["reference", "name", "tenant_id", "client_id"];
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
        self.use_environment
            != self
                .initial
                .get("secret_env")
                .is_some_and(|v| !v.is_empty())
            || self.make_default != self.was_default()
            || self
                .initial
                .iter()
                .any(|(key, value)| self.inputs[key].read(cx).value().as_ref() != value)
    }

    fn was_default(&self) -> bool {
        self.tenant
            .as_ref()
            .is_some_and(|k| self.initial.get("default_tenant") == Some(k))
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
                if self.adding {
                    self.pane = Pane::Connection;
                }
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
        self.feedback.clear();
        self.error = false;
        self.input_events.clear();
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
            self.input_events.push(cx.subscribe(&input, |s, _, ev, cx| {
                if matches!(ev, InputEvent::Change) {
                    s.feedback.clear();
                    s.removing = false;
                    cx.notify();
                }
            }));
            inputs.insert(key, input);
        };
        self.use_environment = profile.secret_env.is_some();
        self.scope_open = false;
        self.branding_open = false;
        self.advanced_open = false;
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
        self.make_default = self.was_default();
        let branding = doc
            .for_snapshot(&self.estate.snapshot().tenant)
            .map(|c| c.branding)
            .unwrap_or_else(|_| v.branding.clone());
        self.configured = branding.theme.clone();
        self.themes = covers::styles(&branding);
        self.draw(cx);
    }
    fn form(&self, keys: &[&'static str], cx: &Context<Self>) -> Div {
        let editor = &words(cx).desktop.settings.editor;
        let fields = keys.iter().map(|&key| {
            let plain = key
                .strip_prefix("tenant_")
                .filter(|v| *v != "id")
                .unwrap_or(key);
            let label = match key {
                "new_secret" if self.tenant.is_none() => &words(cx).gpui.client_secret,
                "reference" => &words(cx).gpui.reference_name,
                _ => editor
                    .get(plain)
                    .or_else(|| editor.get(&format!("field_{plain}")))
                    .map(String::as_str)
                    .unwrap_or(plain),
            };
            let mut row = h_flex()
                .min_h(px(46.))
                .py_1p5()
                .gap_4()
                .child(div().w(relative(0.3)).flex_none().child(label.to_owned()));
            if plain == "theme" && !self.themes.is_empty() {
                let value = self.inputs[key].read(cx).value().to_string();
                let mut opts = vec![];
                if key == "tenant_theme" {
                    opts.push((editor["inherited"].clone(), String::new(), value.is_empty()));
                }
                opts.extend(
                    self.themes
                        .iter()
                        .map(|t| (t.title.clone(), t.name.clone(), value == t.name)),
                );
                let title = opts
                    .iter()
                    .find(|v| v.2)
                    .map(|v| v.0.clone())
                    .unwrap_or(value);
                row = row.child(picker(
                    crate::components::plain(key)
                        .label(title)
                        .disabled(self.running()),
                    opts,
                    cx.processor(move |s, v, win, cx| {
                        s.inputs[key].update(cx, |input, cx| input.set_value(v, win, cx));
                        cx.notify();
                    }),
                ));
            } else if plain == "cloud" {
                let value = self.inputs[key].read(cx).value().to_string();
                let names = &words(cx).desktop.settings.cloud_options;
                let mut opts = vec![];
                let inherited = format!(
                    "{} · {}",
                    editor["inherited"], names[&self.initial["cloud"]]
                );
                if key == "tenant_cloud" {
                    opts.push((inherited.clone(), String::new(), value.is_empty()));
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
                let label = names.get(&value).unwrap_or(&inherited).clone();
                row = row.child(picker(
                    crate::components::plain(key)
                        .label(label)
                        .disabled(self.running()),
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
                            .disabled(self.running())
                            .id(key)
                            .aria_label(label.to_owned()),
                    ),
                );
            }
            row.into_any_element()
        });
        rows(fields, (0., 0.), cx)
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
                if reference.is_empty()
                    || !reference
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                {
                    anyhow::bail!("{}", a["invalid_reference"]);
                }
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
                if !p.tenant_id.eq_ignore_ascii_case(&text("tenant_id"))
                    || !p.client_id.eq_ignore_ascii_case(&text("client_id"))
                {
                    p.secret_ref = None;
                }
                p.name = text("name");
                if p.name.is_empty() {
                    anyhow::bail!("{}", a["invalid_name"]);
                }
                p.tenant_id = text("tenant_id");
                p.client_id = text("client_id");
                if self.use_environment {
                    p.secret_env = Some(
                        optional("secret_env")
                            .context(words(cx).gpui.secret_env_missing.clone())?,
                    );
                    p.secret_ref = None;
                } else {
                    p.secret_env = None;
                    let secret = self.inputs["new_secret"].read(cx).value().to_string();
                    if !secret.is_empty() {
                        secrets.insert(reference.clone(), secret);
                    } else if p.secret_ref.is_none()
                        && (test || !self.initial["secret_env"].is_empty())
                    {
                        anyhow::bail!("{}", words(cx).gpui.secret_native_missing);
                    }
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
                if self.make_default || values.tenants.len() == 1 {
                    values.default_tenant = Some(reference.clone());
                } else if self.was_default() {
                    values.default_tenant = None;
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
            .unwrap_or_else(|| {
                a[if self.pane == Pane::Connection {
                    "new_tenant"
                } else {
                    "select_tenant"
                }]
                .clone()
            });
        h_flex()
            .gap_2()
            .when(!opts.is_empty(), |v| {
                v.child(picker(
                    plain("tenant")
                        .tooltip(words(cx).gpui.tenant_menu.clone())
                        .label(title)
                        .disabled(self.running()),
                    opts,
                    cx.processor(|s, id, win, cx| {
                        if s.tenant.as_ref() != Some(&id) {
                            s.request(Pending::Tenant(Some(id)), win, cx);
                        }
                    }),
                ))
            })
            .when(
                self.pane == Pane::Connection && self.tenant.is_some(),
                |v| {
                    v.child(
                        plain("add-tenant")
                            .disabled(self.running())
                            .label(a["add_tenant"].clone())
                            .on_click(cx.listener(|s, _, win, cx| {
                                s.request(Pending::Tenant(None), win, cx);
                            })),
                    )
                },
            )
    }
    fn connection(&self, doc: &ConfigDocument, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let a = &w.desktop.settings.editor;
        let p = palette(cx);
        let saved = self
            .tenant
            .as_ref()
            .and_then(|k| doc.values.tenants.get(k))
            .is_some_and(|profile| {
                profile.secret_ref.is_some()
                    && ["tenant_id", "client_id"]
                        .iter()
                        .all(|key| self.inputs[key].read(cx).value().as_ref() == self.initial[key])
            });
        let hint = if self.use_environment {
            &a["env_detail"]
        } else if saved {
            &a["secret_saved"]
        } else {
            &a["secret_detail"]
        };
        let single = doc.values.tenants.len() + usize::from(self.tenant.is_none()) == 1;
        let source =
            h_flex()
                .min_h(px(46.))
                .py_1p5()
                .gap_4()
                .child(
                    div()
                        .w(relative(0.3))
                        .flex_none()
                        .child(a["secret_source"].clone()),
                )
                .child(segments(cx).children(
                    [("native_store", false), ("environment", true)].map(|(key, env)| {
                        let active = self.use_environment == env;
                        segment(key, active, cx)
                            .disabled(self.running())
                            .label(a[key].clone())
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if s.use_environment != env {
                                    s.use_environment = env;
                                    s.feedback.clear();
                                    s.removing = false;
                                    cx.notify();
                                }
                            }))
                    }),
                ));
        v_flex()
            .gap_3()
            .when(
                self.tenant.is_some() || !doc.values.tenants.is_empty(),
                |v| v.child(self.select_tenant(cx)),
            )
            .when(self.tenant.is_none(), |v| {
                v.child(note(&w.gpui.tenant_reference_hint, cx))
            })
            .child(
                group(cx).child(rows(
                    [
                        self.form(CONNECTION, cx),
                        self.form(&["tenant_cloud"], cx),
                        source,
                        self.form(
                            if self.use_environment {
                                &["secret_env"]
                            } else {
                                &["new_secret"]
                            },
                            cx,
                        ),
                    ]
                    .map(IntoElement::into_any_element),
                    (0., 0.),
                    cx,
                )),
            )
            .child(note(hint, cx))
            .when(!single, |v| {
                v.child(
                    Checkbox::new("default-tenant")
                        .checked(self.make_default)
                        .disabled(self.running())
                        .label(a["default_tenant"].clone())
                        .on_change(cx.listener(|s, checked, _, cx| {
                            s.make_default = *checked;
                            s.feedback.clear();
                            cx.notify();
                        })),
                )
            })
            .child(
                group(cx).px_1().child(
                    Accordion::new("profile-overrides")
                        .bordered(false)
                        .multiple(true)
                        .h_auto()
                        .item(|item| {
                            item.title(a["collection_audit"].clone())
                                .open(self.scope_open)
                                .child(
                                    v_flex()
                                        .gap_3()
                                        .child(note(&a["override_detail"], cx))
                                        .child(self.form(
                                            &[
                                                "tenant_subscriptions",
                                                "tenant_concurrency",
                                                "tenant_required_tags",
                                            ],
                                            cx,
                                        ))
                                        .child(note(&a["list_hint"], cx)),
                                )
                        })
                        .item(|item| {
                            item.title(a["report_branding"].clone())
                                .open(self.branding_open)
                                .child(
                                    v_flex()
                                        .gap_3()
                                        .child(note(&a["override_detail"], cx))
                                        .child(self.form(
                                            &[
                                                "tenant_company",
                                                "tenant_title",
                                                "tenant_theme",
                                                "tenant_logo",
                                            ],
                                            cx,
                                        )),
                                )
                        })
                        .on_toggle_click(cx.listener(|s, open: &[usize], _, cx| {
                            s.scope_open = open.contains(&0);
                            s.branding_open = open.contains(&1);
                            cx.notify();
                        })),
                ),
            )
            .when(self.tenant.is_some(), |v| {
                v.child(
                    h_flex()
                        .gap_2()
                        .child(
                            plain("remove")
                                .text_color(p.danger_text)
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
                        .when(self.removing, |v| {
                            v.child(note(&a["remove_detail"], cx).flex_1()).child(
                                plain("cancel-removal").label(a["cancel"].clone()).on_click(
                                    cx.listener(|s, _, _, cx| {
                                        s.removing = false;
                                        cx.notify()
                                    }),
                                ),
                            )
                        }),
                )
            })
    }

    fn collect_ready(&self) -> bool {
        self.document
            .as_ref()
            .and_then(|d| d.values.tenants.get(self.tenant.as_ref()?))
            .is_some_and(|t| t.secret_ref.is_some() || t.secret_env.is_some())
    }

    fn edit_actions(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let a = &w.desktop.settings.editor;
        let connection = self.pane == Pane::Connection;
        let dirty = self.dirty(cx);
        let locked = self.running() || self.removing;
        let can_collect = connection && self.collect_ready() && !dirty;
        let footer = v_flex()
            .flex_none()
            .gap_2()
            .px_6()
            .py_3()
            .border_t(HAIR)
            .border_color(palette(cx).line);
        footer
            .when(
                connection && self.tenant.is_some() && !dirty && !can_collect,
                |v| v.child(note(&w.gpui.inactive_credential, cx)),
            )
            .when(connection && dirty, |v| {
                v.child(note(&w.gpui.access_hint, cx))
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .when(connection, |v| {
                        v.child(
                            plain("test")
                                .disabled(locked)
                                .label(a["test"].clone())
                                .on_click(cx.listener(|s, _, win, cx| s.submit(true, win, cx))),
                        )
                    })
                    .when(!can_collect, |v| {
                        v.child(
                            primary("save")
                                .disabled(locked || !dirty)
                                .label(a["save"].clone())
                                .on_click(cx.listener(|s, _, win, cx| s.submit(false, win, cx))),
                        )
                    })
                    .when(dirty, |v| {
                        v.child(
                            plain("discard")
                                .disabled(self.running())
                                .label(a["discard"].clone())
                                .on_click(cx.listener(|s, _, win, cx| {
                                    s.removing = false;
                                    s.populate(win, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .when(can_collect, |v| {
                        v.child(
                            primary("continue-collection")
                                .disabled(locked)
                                .label(w.gpui.collect_next.clone())
                                .on_click(
                                    cx.listener(|s, _, win, cx| {
                                        s.go(Route::Collect, None, win, cx)
                                    }),
                                ),
                        )
                    }),
            )
    }

    pub(super) fn settings(&self, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let t = &d.settings;
        let a = &t.editor;
        let mut side = v_flex().flex_none().w(px(224.)).gap_0p5().p_2p5();
        let mut heading = match self.pane {
            Pane::Collection => &d.shell.collect,
            Pane::Websites => &w.common.websites.title,
            _ => &t.appearance,
        };
        for (pane, name, icon) in [
            (Pane::Appearance, &t.appearance, IconName::Monitor),
            (Pane::Connection, &a["tenants"], IconName::KeyRound),
            (Pane::Defaults, &a["defaults"], IconName::Settings),
            (Pane::Shortcuts, &t.shortcuts, IconName::Command),
            (Pane::Diagnostics, &w.gpui.diagnostics, IconName::Database),
            (Pane::About, &t.about, IconName::Info),
        ] {
            if self.pane == pane {
                heading = name;
            }
            side = side.child(
                row(("pane", pane as usize), self.pane == pane, cx)
                    .toggled(self.pane == pane)
                    .w_full()
                    .px_2()
                    .accessibility_label(name.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .child(navigation_label(icon, name).flex_1().min_w_0())
                            .when(
                                pane == Pane::About && Updates::shared(cx).read(cx).phase.waiting(),
                                |v| v.child(dot(on_row(self.pane == pane, p.accent, cx))),
                            ),
                    )
                    .on_click(cx.listener(move |s, _, win, cx| {
                        if s.pane != pane {
                            s.request(Pending::Pane(pane), win, cx);
                        }
                    })),
            );
        }
        side = side.child(
            v_flex()
                .gap_2()
                .px_2()
                .pt_4()
                .child(caption(&t.configuration, cx))
                .child(
                    plain("load-config")
                        .accessibility_label(a["load_config"].clone())
                        .child(navigation_label(IconName::FolderOpen, &a["load_config"]))
                        .disabled(self.running())
                        .on_click(cx.listener(|s, _, win, cx| s.choose(win, cx))),
                )
                .when_some(self.document.as_ref(), |v, doc| {
                    let path = doc
                        .source
                        .clone()
                        .unwrap_or_else(azdocs::config::default_config_path);
                    v.child(
                        div().text_xs().text_color(p.secondary).truncate().child(
                            path.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string(),
                        ),
                    )
                }),
        );
        if self.pane == Pane::Connection
            && self
                .document
                .as_ref()
                .is_some_and(|doc| doc.values.tenants.is_empty() && !doc.has_legacy())
        {
            heading = &a["empty_title"];
        }
        let editing = self.pending.is_none()
            && matches!(self.pane, Pane::Connection | Pane::Defaults)
            && self.document.as_ref().is_some_and(|d| !d.has_legacy());
        let mut body = v_flex()
            .w_full()
            .max_w(px(700.))
            .mx_auto()
            .gap_4()
            .px_6()
            .py_5()
            .child(
                div()
                    .text_size(rems(20. / 15.))
                    .font_weight(FontWeight::BOLD)
                    .child(heading.clone()),
            );
        if self.pane == Pane::Defaults
            && self.estate.path.is_some()
            && let Some(keys) = &self.estate.required
        {
            let g = &d.governance;
            let required = if keys.is_empty() {
                g.not_enforced.clone()
            } else {
                azdocs::labels::fill(&g.required_tags_from, &[("tags", &keys.join(", "))])
            };
            body = body.child(titled(
                &g.required,
                None,
                group(cx).py_2p5().child(required),
                cx,
            ));
        }
        if self.pane == Pane::Appearance {
            let notify = self.activity.read(cx).notify;
            let current = self.owner.upgrade().map(|o| o.read(cx).appearance);
            let line =
                |content: AnyElement| h_flex().min_h(px(44.)).child(content).into_any_element();
            let theme = h_flex()
                .min_h(px(46.))
                .gap_4()
                .child(div().flex_1().child(t.theme.clone()))
                .child(segments(cx).children(
                    [Appearance::System, Appearance::Light, Appearance::Dark].map(|mode| {
                        let owner = self.owner.clone();
                        segment(mode.key(), current == Some(mode), cx)
                            .icon(
                                Icon::new(match mode {
                                    Appearance::System => IconName::Monitor,
                                    Appearance::Light => IconName::Sun,
                                    Appearance::Dark => IconName::Moon,
                                })
                                .small(),
                            )
                            .label(t.theme_options[mode.key()].clone())
                            .on_click(cx.listener(move |_, _, win, cx| {
                                let _ = owner.update(cx, |s, cx| s.appearance(mode, win, cx));
                                cx.notify();
                            }))
                    }),
                ))
                .into_any_element();
            let motion = line(
                Switch::new("motion")
                    .checked(cx.reduce_motion())
                    .label(w.gpui.reduce_motion.clone())
                    .on_change(cx.listener(|_, checked, _, cx| {
                        cx.set_reduce_motion(*checked);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            let alerts = line(
                Switch::new("job-notify")
                    .checked(notify)
                    .label(w.gpui.job_notify.clone())
                    .on_change(cx.listener(|s, _, _, cx| {
                        s.activity
                            .update(cx, |bar, cx| bar.toggle_notifications(cx));
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            // Elsewhere the sidebar is solid, and there is nothing to set.
            let see_through = crate::theme::material() != WindowBackgroundAppearance::Opaque;
            let glass = h_flex()
                .min_h(px(46.))
                .gap_4()
                .child(div().flex_1().child(w.gpui.glass_opacity.clone()))
                .when(GlassOpacity::get(cx).0.is_some(), |v| {
                    v.child(
                        plain("glass-reset")
                            .small()
                            .label(w.gpui.glass_opacity_reset.clone())
                            .on_click(|_, _, cx| {
                                cx.set_global(GlassOpacity::default());
                                Shell::remember_glass(cx);
                            }),
                    )
                })
                .child(div().w(px(180.)).child(
                    Slider::new(&self.glass).accessibility_label(w.gpui.glass_opacity.clone()),
                ))
                .child(div().w(px(40.)).text_right().text_color(p.secondary).child(
                    azdocs::labels::fill(&w.gpui.percent, &[("value", &GlassOpacity::percent(cx))]),
                ))
                .into_any_element();
            body = body
                .child(group(cx).child(rows(
                    [theme].into_iter().chain(see_through.then_some(glass)),
                    (0., 0.),
                    cx,
                )))
                .when(see_through, |v| {
                    v.child(note(&w.gpui.glass_opacity_hint, cx))
                })
                .child(group(cx).child(rows([motion, alerts], (0., 0.), cx)))
                .child(note(&w.gpui.job_notify_hint, cx));
        } else if self.pane == Pane::Diagnostics {
            body = body
                .map(|v| {
                    #[cfg(feature = "dev-stats")]
                    let v = v.child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                plain("frame-stats")
                                    .label(w.gpui.frame_stats.clone())
                                    .on_click(|_, win, cx| {
                                        win.dispatch_action(Box::new(CycleStats), cx)
                                    }),
                            )
                            .child(
                                plain("reset-stats")
                                    .label(w.gpui.reset_frame_stats.clone())
                                    .on_click(|_, win, cx| {
                                        win.dispatch_action(Box::new(ResetStats), cx)
                                    }),
                            ),
                    );
                    v
                })
                .when(!self.activity.read(cx).empty(), |v| {
                    v.child(
                        plain("show-jobs")
                            .self_start()
                            .label(w.gpui.job_details.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.activity.update(cx, |bar, cx| bar.show_history(cx))
                            })),
                    )
                })
                .child(
                    group(cx).py_2p5().child(field(
                        &a["config_file"],
                        &self
                            .document
                            .as_ref()
                            .and_then(|doc| doc.source.clone())
                            .unwrap_or_else(azdocs::config::default_config_path)
                            .display()
                            .to_string(),
                        cx,
                    )),
                )
                .child(titled(
                    &t.store,
                    None,
                    group(cx)
                        .py_2p5()
                        .child(self.estate.path.as_ref().map_or_else(
                            || d.shell.preview_badge.clone(),
                            |v| v.display().to_string(),
                        )),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            plain("open-store")
                                .self_start()
                                .label(t.open_another.clone())
                                .on_click(|_, win, cx| win.dispatch_action(Box::new(OpenData), cx)),
                        )
                        .child(
                            plain("diagnostics")
                                .self_start()
                                .label(a["export"].clone())
                                .disabled(self.document.is_none() || self.running())
                                .on_click(cx.listener(|s, _, win, cx| s.export_settings(win, cx))),
                        ),
                );
        } else if self.pane == Pane::Shortcuts {
            let keys = |name: &str, keys: String| {
                h_flex()
                    .min_h(px(36.))
                    .child(div().flex_1().child(name.to_owned()))
                    .child(div().text_color(p.secondary).child(keys))
                    .into_any_element()
            };
            let operations = [
                (&w.gpui.find_anything, &SearchResources as &dyn Action),
                (&w.gpui.next_view, &NextView),
                (&w.gpui.previous_view, &PreviousView),
                (&d.shell.open_data, &OpenData),
                (&w.gpui.back, &GoBack),
                (&w.gpui.forward, &GoForward),
                (&w.gpui.new_window, &NewWindow),
                (&w.gpui.close_window, &CloseWindow),
            ]
            .map(|(name, action)| keys(name, win.keystroke_text_for(action, cx)));
            let topology = &d.topology;
            let map = [
                (&w.gpui.show_map, "M"),
                (&topology.tools.focus_mode, "F"),
                (&topology.graph.open_record, "↩"),
                (&w.gpui.estate_focus, "R"),
                (&w.gpui.fit_canvas, "0"),
            ]
            .map(|(name, key)| keys(name, key.to_owned()));
            let places = Place::ALL.map(|v| keys(v.item(cx).0, v.shortcut(win, cx).to_string()));
            body = body
                .child(titled(
                    &w.gpui.operations,
                    None,
                    group(cx).child(rows(operations, (0., 0.), cx)),
                    cx,
                ))
                .child(titled(
                    &w.gpui.estate_split,
                    None,
                    group(cx).child(rows(map, (0., 0.), cx)),
                    cx,
                ))
                .child(titled(
                    &w.gpui.places,
                    None,
                    group(cx).child(rows(places, (0., 0.), cx)),
                    cx,
                ));
        } else if self.pane == Pane::About {
            body = body.child(self.about(cx));
        } else if self.pane == Pane::Websites {
            body = body.child(self.websites(cx));
        } else if let Some(doc) = &self.document {
            if doc.has_legacy() {
                body = body.child(a["legacy_detail"].clone()).child(
                    plain("migrate")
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
            } else if self.pane == Pane::Collection && !self.collect_ready() {
                body = body
                    .child(if self.tenant.is_some() {
                        w.gpui.inactive_credential.clone()
                    } else {
                        w.gpui.collection_setup.clone()
                    })
                    .when(!doc.values.tenants.is_empty(), |v| {
                        v.child(self.select_tenant(cx))
                    })
                    .child(
                        primary("setup-tenant")
                            .self_start()
                            .label(a["setup"].clone())
                            .on_click(cx.listener(|s, _, win, cx| {
                                s.go(Route::Settings, Some(Pane::Connection), win, cx)
                            })),
                    );
            } else if self.pane == Pane::Collection {
                body = body
                    .child(self.select_tenant(cx))
                    .child(note(&w.gpui.collect_detail, cx));
                if let Ok(config) = doc.resolve(self.tenant.as_deref()) {
                    let scope = if config.collect.subscriptions.is_empty() {
                        d.inventory.all_visible.clone()
                    } else {
                        config.collect.subscriptions.join(", ")
                    };
                    body = body.child(
                        group(cx)
                            .py_2p5()
                            .gap_3()
                            .child(field(&a["scope"], &scope, cx))
                            .child(field(
                                &t.database,
                                &config.storage.db_path.display().to_string(),
                                cx,
                            )),
                    );
                }
                body = body
                    .child(
                        group(cx).py_2p5().child(
                            Checkbox::new("auto-capture")
                                .checked(self.auto_capture)
                                .disabled(self.running())
                                .label(w.gpui.capture_after.clone())
                                .on_change(cx.listener(|s, checked, _, cx| {
                                    s.auto_capture = *checked;
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        primary("start-collection")
                            .self_start()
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
            } else if self.pane == Pane::Connection {
                body = body.child(self.connection(doc, cx));
            } else {
                body = body
                    .child(titled(
                        &a["database"],
                        None,
                        group(cx).child(self.form(&["db_path", "cloud"], cx)),
                        cx,
                    ))
                    .child(
                        titled(
                            &a["collection_audit"],
                            None,
                            group(cx).child(self.form(AUDIT, cx)),
                            cx,
                        )
                        .child(note(&a["list_hint"], cx)),
                    )
                    .child(titled(
                        &a["branding"],
                        None,
                        group(cx).child(
                            self.form(&["company", "title", "subtitle", "theme", "logo"], cx),
                        ),
                        cx,
                    ))
                    .child(
                        group(cx).px_1().child(
                            Accordion::new("advanced-settings")
                                .bordered(false)
                                .h_auto()
                                .item(|item| {
                                    item.title(a["advanced"].clone())
                                        .open(self.advanced_open)
                                        .child(self.form(
                                            &[
                                                "primary_color",
                                                "accent_color",
                                                "page_size",
                                                "margin",
                                                "footer",
                                                "labels",
                                                "font_family",
                                                "mono_family",
                                                "font_dir",
                                            ],
                                            cx,
                                        ))
                                })
                                .on_toggle_click(cx.listener(|s, open: &[usize], _, cx| {
                                    s.advanced_open = !open.is_empty();
                                    cx.notify()
                                })),
                        ),
                    );
            }
        }
        if self.pending.is_some() {
            body = v_flex()
                .w_full()
                .max_w(px(700.))
                .mx_auto()
                .gap_3()
                .px_6()
                .py_5()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(a["leave_title"].clone()),
                )
                .child(a["leave_detail"].clone())
                .child(
                    h_flex()
                        .gap_2()
                        .child(primary("keep-editing").label(a["stay"].clone()).on_click(
                            cx.listener(|s, _, win, cx| {
                                s.pending = None;
                                if s.route != Route::Settings {
                                    s.go(Route::Settings, None, win, cx);
                                }
                                cx.notify();
                            }),
                        ))
                        .child(
                            plain("discard-and-switch")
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
        h_flex()
            .items_stretch()
            .bg(p.canvas)
            .min_h_0()
            .flex_1()
            .when(self.route == Route::Settings, |v| {
                v.child(
                    div()
                        .id("preferences-list")
                        .w(px(224.))
                        .bg(p.sheet)
                        .overflow_y_scrollbar()
                        .flex_none()
                        .child(side),
                )
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .border_l(HAIR)
                    .border_color(p.line)
                    .child(
                        div()
                            .id(("settings", self.pane as usize))
                            .flex_1()
                            .overflow_y_scrollbar()
                            .child(body),
                    )
                    .when(editing, |v| v.child(self.edit_actions(cx))),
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

#[cfg(test)]
mod profile_tests {
    use super::{ConfigDocument, Pane, Route};
    use gpui_kit::{AppContext, px};
    use std::sync::Arc;
    #[gpui_kit::test]
    fn unit_credential_switch_displays_one_method_and_discard_restores_the_profile(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::test::TestWindowExt;
        let (window, shell) = crate::shell::tests::open(cx, 960.);
        cx.update_window(window, |_, win, cx| {
            shell.update(cx, |s, cx| s.show(Route::Settings, win, cx));
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window,|_,win,cx|{
        let tools=shell.read(cx).workspace.as_ref().unwrap().tools.clone();
        tools.update(cx,|s,cx|{
            s.document=Some(Arc::new(ConfigDocument::parse("[tenants.work]\nname='Work'\ntenant_id='00000000-0000-0000-0000-000000000001'\nclient_id='00000000-0000-0000-0000-000000000002'\nsecret_env='TEST_ENV'",None).unwrap()));
            s.pane=Pane::Connection;
            s.tenant=Some("work".to_owned());
            s.populate(win,cx);
            cx.notify();
        });
        win.render_frame(cx);
        assert!(tools.read(cx).use_environment);
        assert!(win.try_find("continue-collection").is_some());
        win.click("native_store",cx);
        win.render_frame(cx);
        assert!(tools.read(cx).dirty(cx));
        assert!(!tools.read(cx).use_environment);
        assert!(win.try_find("continue-collection").is_none());
        assert!(win.find("save").bounds().right()<=px(960.));
        crate::shell::tests::go(&shell, Route::Collect, win, cx);
        assert!(tools.read(cx).pane==Pane::Connection);
        win.click("keep-editing",cx);
    }).unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            let tools = shell.read(cx).workspace.as_ref().unwrap().tools.clone();
            win.render_frame(cx);
            assert_eq!(shell.read(cx).route, Route::Settings);
            assert!(tools.read(cx).dirty(cx));
            win.click("discard", cx);
            win.render_frame(cx);
            assert!(tools.read(cx).use_environment);
            assert!(!tools.read(cx).dirty(cx));
            win.click("continue-collection", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            let tools = shell.read(cx).workspace.as_ref().unwrap().tools.clone();
            win.render_frame(cx);
            assert_eq!(shell.read(cx).route, Route::Collect);
            assert!(tools.read(cx).pane == Pane::Collection);
            assert!(!tools.read(cx).auto_capture);
            assert!(!tools.read(cx).running());
        })
        .unwrap();
    }
}
