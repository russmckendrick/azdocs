//! Settings › About: the version, where to read more, and updates.
use super::*;
use crate::updates::{Phase, Updates};
use azdocs::update::{Install, UPGRADE, Version};
use gpui_kit::component::switch::Switch;

const SOURCE: &str = "https://github.com/russmckendrick/azdocs";

/// The licences that ship with azdocs, where each package puts them.
fn notices() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let folder = exe.parent()?;
    ["../Resources/notices", "notices", "../share/doc/azdocs"]
        .iter()
        .map(|place| folder.join(place))
        .find(|path| path.is_dir())
}

impl Tools {
    pub(super) fn about(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.gpui.updates;
        let p = palette(cx);
        let version = azdocs::labels::fill(
            &w.desktop.settings.about_detail,
            &[("version", &Version::current())],
        );
        let intro = h_flex()
            .gap_4()
            .py_3()
            .child(azdocs_mark(cx).size(px(64.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(rems(20. / 15.))
                            .font_weight(FontWeight::BOLD)
                            .child(w.gpui.title.clone()),
                    )
                    .child(version)
                    .child(div().text_color(p.secondary).child(t.tagline.clone())),
            );
        let link = |id: &'static str, name: &str, open: Box<dyn Fn(&mut App)>| {
            row(id, false, cx)
                .w_full()
                .h(px(40.))
                .px_0()
                .accessibility_label(name.to_owned())
                .child(
                    h_flex()
                        .w_full()
                        .child(div().flex_1().child(name.to_owned()))
                        .child(
                            Icon::new(IconName::ArrowUpRight)
                                .small()
                                .text_color(p.accent),
                        ),
                )
                .on_click(move |_, _, cx| open(cx))
                .into_any_element()
        };
        let page = |path: &str| -> Box<dyn Fn(&mut App)> {
            let url = format!("{SOURCE}{path}");
            Box::new(move |cx| cx.open_url(&url))
        };
        let mut links = vec![
            link(
                "about-docs",
                &w.desktop.settings.docs,
                page("/tree/main/docs"),
            ),
            link("about-source", &t.source, page("")),
            link("about-releases", &t.releases, page("/releases")),
            link("about-problem", &t.problem, page("/issues")),
        ];
        if let Some(folder) = notices() {
            let open = move |cx: &mut App| cx.open_with_system(&folder);
            links.push(link("about-licences", &t.licences, Box::new(open)));
        }
        v_flex()
            .gap_4()
            .child(group(cx).child(intro))
            .child(self.updates(cx))
            .child(group(cx).child(rows(links, (0., 0.), cx)))
            .child(note(&t.legal, cx))
    }

    fn updates(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.gpui.updates;
        let p = palette(cx);
        let shared = Updates::shared(cx);
        let updates = shared.read(cx);
        let phase = &updates.phase;
        if !updates.install.can_check() {
            let why = match updates.install {
                Install::Translocated => &t.translocated,
                _ => &t.not_installed,
            };
            return titled(&t.heading, None, group(cx).py_2p5().child(why.clone()), cx);
        }
        let automatic = h_flex()
            .min_h(px(44.))
            .child(
                Switch::new("update-automatic")
                    .checked(updates.automatic)
                    .label(t.automatic.clone())
                    .on_change(|on, _, cx| {
                        let on = *on;
                        Shell::remember_updates(on);
                        Updates::shared(cx).update(cx, |s, cx| {
                            s.automatic = on;
                            cx.notify();
                        });
                    }),
            )
            .into_any_element();
        let next = updates.next(cx);
        let working = matches!(phase, Phase::Downloading(..) | Phase::Installing(_));
        // The download page has the notes on it already.
        let notes = updates.install != Install::Package
            && matches!(phase, Phase::Available(_) | Phase::Failed(Some(_), _));
        let by_brew = updates.install == Install::Homebrew && matches!(phase, Phase::Available(_));
        let text = phase.text(cx);
        let buttons = h_flex()
            .flex_none()
            .gap_2()
            .when(notes, |v| {
                v.child(
                    plain("update-notes")
                        .label(t.notes.clone())
                        .on_click(|_, _, cx| {
                            let page = Updates::shared(cx).read(cx).page();
                            cx.open_url(&page);
                        }),
                )
            })
            .map(|v| match next {
                Some(name) => v.child(
                    primary("update-next")
                        .label(name.to_owned())
                        .on_click(|_, _, cx| Updates::shared(cx).update(cx, |s, cx| s.go_on(cx))),
                ),
                None => v.child(
                    plain("update-look")
                        .label(t.look.clone())
                        .disabled(phase.busy())
                        .on_click(|_, _, cx| {
                            Updates::shared(cx).update(cx, |s, cx| s.look(true, cx))
                        }),
                ),
            });
        let status = v_flex()
            .gap_2()
            .py_2p5()
            .child(
                h_flex()
                    .min_h(px(30.))
                    .gap_4()
                    .child(
                        div()
                            .id("update-status")
                            .role(Role::Status)
                            .aria_label(text.clone())
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .when(matches!(phase, Phase::Failed(..)), |v| {
                                v.text_color(p.danger_text)
                            })
                            .child(text),
                    )
                    .when(!working, |v| v.child(buttons)),
            )
            .children(phase.part().map(|part| meter(part, p.accent, cx)))
            .when(by_brew, |v| {
                v.child(note(&t.homebrew, cx).px_0()).child(
                    div()
                        .px_2p5()
                        .py_2()
                        .rounded(px(10.))
                        .bg(p.track)
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .child(UPGRADE),
                )
            })
            .into_any_element();
        titled(
            &t.heading,
            None,
            group(cx).child(rows([status, automatic], (0., 0.), cx)),
            cx,
        )
        .child(note(&t.automatic_hint, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use azdocs::update::Release;
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    fn show(cx: &mut TestAppContext, install: Install, phase: Phase) -> AnyWindowHandle {
        let (window, shell) = crate::shell::tests::open_at(cx, 960., 590.);
        cx.update_window(window, |_, win, cx| {
            Updates::shared(cx).update(cx, |s, cx| {
                s.install = install;
                s.phase = phase;
                cx.notify();
            });
            shell.update(cx, |s, cx| s.show_about(win, cx));
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| win.render_frame(cx))
            .unwrap();
        window
    }

    fn release() -> Release {
        Release::new(Version::parse("9.1.0").unwrap(), 10)
    }

    #[gpui_kit::test]
    fn unit_about_fits_every_step_of_an_update_at_minimum_size(cx: &mut TestAppContext) {
        let direct = || Install::Direct("/Applications/azdocs.app".into());
        let why = "the new app is signed by someone else".to_owned();
        for (install, phase, button) in [
            (direct(), Phase::Latest, Some("update-look")),
            (direct(), Phase::Available(release()), Some("update-next")),
            (direct(), Phase::Downloading(release(), 4), None),
            (direct(), Phase::Ready(release()), Some("update-next")),
            (
                direct(),
                Phase::Failed(Some(release()), why.clone()),
                Some("update-next"),
            ),
            (
                Install::Homebrew,
                Phase::Available(release()),
                Some("update-next"),
            ),
            (
                Install::Package,
                Phase::Available(release()),
                Some("update-next"),
            ),
        ] {
            let window = show(cx, install, phase.clone());
            cx.update_window(window, |_, win, _| {
                for id in ["update-look", "update-next"] {
                    assert_eq!(win.try_find(id).is_some(), button == Some(id), "{phase:?}");
                }
                if let Some(id) = button {
                    assert!(win.find(id).bounds().right() <= px(960.), "{phase:?}");
                }
            })
            .unwrap();
        }
    }

    #[gpui_kit::test]
    fn unit_about_offers_no_check_when_run_from_a_build_folder(cx: &mut TestAppContext) {
        let window = show(cx, Install::Development, Phase::Idle);
        cx.update_window(window, |_, win, _| {
            assert!(win.find("about-docs").visible());
            for id in ["update-look", "update-next", "update-automatic"] {
                assert!(win.try_find(id).is_none(), "{id}");
            }
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_homebrew_copy_gets_the_command_to_paste(cx: &mut TestAppContext) {
        let window = show(cx, Install::Homebrew, Phase::Available(release()));
        cx.update_window(window, |_, win, cx| win.click("update-next", cx))
            .unwrap();
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(UPGRADE));
    }

    #[gpui_kit::test]
    fn unit_waiting_update_marks_settings_and_is_announced_once(cx: &mut TestAppContext) {
        let (window, shell) = crate::shell::tests::open(cx, 1200.);
        cx.update(|cx| {
            Updates::shared(cx).update(cx, |s, cx| {
                s.install = Install::Package;
                s.phase = Phase::Available(release());
                cx.emit(crate::updates::Notice("out".into()));
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(shell.read(cx).notice.as_deref(), Some("out"));
            shell.update(cx, |s, cx| s.show_about(win, cx));
            assert_eq!(shell.read(cx).notice, None);
            assert_eq!(shell.read(cx).route, Route::Settings);
            // About shows this one already.
            Updates::shared(cx).update(cx, |s, cx| {
                s.phase = Phase::Ready(release());
                cx.emit(crate::updates::Notice(s.phase.text(cx)));
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| assert_eq!(shell.read(cx).notice, None));
    }

    #[gpui_kit::test]
    fn unit_restart_waits_when_settings_have_unsaved_changes(cx: &mut TestAppContext) {
        let ready = Phase::Ready(release());
        let window = show(cx, Install::Direct("/nowhere/azdocs.app".into()), ready);
        let (other, shell) = {
            let opened = cx.update(|cx| {
                let bounds = Bounds::new(Default::default(), size(px(1200.), px(750.)));
                crate::open_workspace(Source::default(), bounds, cx)
            });
            crate::shell::tests::opened(cx, opened)
        };
        cx.update_window(other, |_, win, cx| {
            shell.update(cx, |s, cx| s.show(Route::Settings, win, cx))
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(other, |_, win, cx| {
            let tools = shell.read(cx).workspace.as_ref().unwrap().tools.clone();
            tools.update(cx, |s, cx| {
                s.inputs["company"].update(cx, |input, cx| input.set_value("draft", win, cx))
            });
            assert!(has_unsaved_settings(cx));
        })
        .unwrap();
        cx.update_window(window, |_, win, cx| win.click("update-next", cx))
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            let expected = &words(cx).gpui.updates.unsaved;
            assert_eq!(shell.read(cx).notice.as_ref(), Some(expected));
        });
    }
}
