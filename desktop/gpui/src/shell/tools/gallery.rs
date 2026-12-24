//! Snapshots › Website screenshots: every address the snapshot found, as a picture of
//! what it showed. Beside the pictures is what is known of the one that is picked.
use super::*;
use crate::shell::shelf::{column, framed, heading, page_shadow, press, quiet, setting};
use azdocs::model::websites::EndpointStatus;

/// The corner of a window on the page, and the shape every capture has.
const CORNER: f32 = 9.;
const SHAPE: f32 = 1440. / 900.;
/// Wide enough for the largest tile on a dense display.
const SMALL: u32 = 1200;
/// The widest a tile gets, so that a few sites do not fill the page.
const LARGEST: f32 = 640.;
/// The name and the date under a tile, with the space round them.
const CAPTION: f32 = 64.;

pub(super) struct Site {
    pub url: String,
    pub resource: String,
    /// The app can photograph it.
    pub ready: bool,
    /// When the stored picture was taken. `None` when there is no picture.
    pub captured: Option<String>,
    /// A key of `common.websites.states`.
    pub state: String,
    pub attempted: Option<String>,
    pub error: Option<String>,
    pub landed: Option<String>,
    pub renderer: Option<String>,
}

impl Site {
    /// The address without what every address has.
    fn host(&self) -> &str {
        let host = self.url.split_once("://").map_or(&*self.url, |v| v.1);
        host.trim_end_matches('/')
    }
}

/// The small pictures by address, with when each was taken.
pub(super) type Thumbnails = BTreeMap<String, (String, Arc<Image>)>;

/// A picture that fills the page, once it has been read.
pub(super) struct Full {
    url: String,
    image: Option<Arc<Image>>,
    _reading: Task<()>,
}

fn stamp(time: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(time).map_or_else(
        |_| time.to_owned(),
        |v| v.to_utc().format("%d %b %Y · %H:%M UTC").to_string(),
    )
}

/// The snapshot's web addresses, and what is known of each.
pub(super) fn sites(e: &Estate) -> anyhow::Result<Vec<Site>> {
    let snap = e.snapshot();
    let store = Store::open_read_only(&e.database)?.with_tenant(Some(&snap.tenant));
    let mut captures: BTreeMap<_, _> = store
        .website_captures(&snap.id, false)?
        .into_iter()
        .map(|c| (c.url.clone(), c))
        .collect();
    Ok(store
        .website_endpoints(&snap.id)?
        .into_iter()
        .map(|site| {
            let url = site.url.unwrap_or(site.resource_name);
            let prior = captures.remove(&url);
            let ready = site.status == EndpointStatus::Ready;
            let state = match &prior {
                Some(prior) => prior.status.as_str(),
                None if ready => "pending",
                None => site.status.as_str(),
            };
            Site {
                // The sample's addresses are made up, so whoever has one of
                // them is a stranger.
                ready: ready && e.path.is_some(),
                state: state.to_owned(),
                resource: site.resource_id,
                captured: prior.as_ref().and_then(|c| c.captured_at.clone()),
                attempted: prior.as_ref().map(|c| c.attempted_at.clone()),
                error: prior.as_ref().and_then(|c| c.error.clone()),
                landed: prior.as_ref().and_then(|c| c.final_url.clone()),
                renderer: prior.and_then(|c| c.renderer),
                url,
            }
        })
        .collect())
}

fn png(e: &Estate, url: &str, w: &Labels) -> anyhow::Result<Vec<u8>> {
    let msg = &w.common.websites.no_image;
    Store::open_read_only(&e.database)?
        .with_tenant(Some(&e.snapshot().tenant))
        .website_png(&e.snapshot().id, url)?
        .context(msg.clone())
}

/// How many pictures go side by side: as few, and so as large, as still show the
/// whole gallery at once. When that cannot be done they are a size that reads well.
fn across(width: f32, height: f32, shelves: [usize; 2]) -> usize {
    let most = ((width / 360.) as usize).clamp(2, 8);
    let least = ((width / LARGEST).ceil() as usize).clamp(2, most);
    (least..=most)
        .find(|&n| {
            let tile = width / n as f32 / SHAPE + CAPTION;
            let lines: usize = shelves.iter().map(|sites| sites.div_ceil(n)).sum();
            lines as f32 * tile <= height
        })
        .unwrap_or(most)
}

impl Tools {
    pub(super) fn load_sites(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let estate = self.estate.clone();
        self.run(
            words(cx).common.websites.preparing.clone(),
            Job::Read,
            win,
            cx,
            move |_, _, _| Ok(Outcome::Sites(sites(&estate)?)),
        );
    }

    /// Takes the list as it now is, and makes the small pictures it still needs.
    pub(super) fn hang(&mut self, sites: Vec<Site>, cx: &mut Context<Self>) {
        let taken = |site: &Site| Some((site.url.clone(), site.captured.clone()?));
        let wanted: Vec<_> = sites
            .iter()
            .filter_map(taken)
            .filter(|(url, at)| self.thumbnails.get(url).is_none_or(|v| v.0 != *at))
            .collect();
        let gone = |url: &String| !sites.iter().any(|site| site.url == *url);
        if self.site.as_ref().is_none_or(gone) {
            let first = sites.iter().find(|s| s.captured.is_some());
            self.site = first.or(sites.first()).map(|s| s.url.clone());
        }
        self.sites = sites;
        if wanted.is_empty() {
            return;
        }
        let e = self.estate.clone();
        let w = cx.global::<Words>().0.clone();
        let (sender, receiver) = async_channel::unbounded();
        // One at a time: a whole estate of full pictures would take a lot of memory.
        let job = cx.background_spawn(async move {
            for (url, at) in wanted {
                let small = png(&e, &url, &w)
                    .ok()
                    .and_then(|png| azdocs::diagram::png::thumbnail(&png, SMALL));
                if let Some(small) = small
                    && sender.try_send((url, at, small)).is_err()
                {
                    return;
                }
            }
        });
        self.shrinking = Some(cx.spawn(async move |this, cx| {
            let _job = job;
            while let Ok((url, at, small)) = receiver.recv().await {
                let image = Arc::new(Image::from_bytes(ImageFormat::Png, small));
                let kept = this.update(cx, |s, cx| {
                    s.thumbnails.insert(url, (at, image));
                    cx.notify();
                });
                if kept.is_err() {
                    return;
                }
            }
        }));
    }

    fn capture(
        &mut self,
        retry: bool,
        url: Option<String>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.estate.path.clone() else {
            return;
        };
        let id = self.estate.snapshot().id.clone();
        self.run(
            words(cx).common.websites.capture_preview.clone(),
            Job::Capture,
            win,
            cx,
            move |w, cancel, _| {
                let (message, status) = jobs::capture(&path, &id, retry, url, &cancel, &w)?;
                Ok(Outcome::Capture(message, status))
            },
        );
    }

    /// Shows the whole picture in place of the others.
    fn enlarge(&mut self, url: String, cx: &mut Context<Self>) {
        let e = self.estate.clone();
        let w = cx.global::<Words>().0.clone();
        let wanted = url.clone();
        let job = cx.background_spawn(async move { png(&e, &wanted, &w) });
        self.site = Some(url.clone());
        self.full = Some(Full {
            url,
            image: None,
            _reading: cx.spawn(async move |this, cx| {
                let read = job.await;
                let _ = this.update(cx, |s, cx| {
                    match (read, &mut s.full) {
                        (Ok(png), Some(full)) => {
                            full.image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)));
                        }
                        (Err(error), _) => {
                            s.full = None;
                            s.feedback = format!("{error:#}");
                            s.error = true;
                        }
                        _ => {}
                    }
                    cx.notify();
                });
            }),
        });
        cx.notify();
    }

    /// Whether a picture was open to close.
    pub(in crate::shell) fn close_picture(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.full.take().is_some()
    }

    fn save_picture(&mut self, url: String, win: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.prompt_for_new_path(std::path::Path::new("."), Some("website.png"));
        let e = self.estate.clone();
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(path))) = ask.await {
                let _ = this.update_in(cx, |s, win, cx| {
                    s.run(
                        words(cx).common.websites.preparing.clone(),
                        Job::Save,
                        win,
                        cx,
                        move |w, _, _| {
                            std::fs::write(path, png(&e, &url, &w)?)?;
                            Ok(Outcome::Message(w.common.websites.saved.clone()))
                        },
                    )
                });
            }
        })
        .detach();
    }

    fn state_color(&self, site: &Site, cx: &App) -> Hsla {
        let p = palette(cx);
        match site.state.as_str() {
            "captured" => p.success,
            "failed" => p.danger,
            "running" => p.accent,
            "cancelled" | "interrupted" | "missing_evidence" => p.warning,
            _ => p.neutral,
        }
    }

    pub(super) fn websites(&self, win: &Window, cx: &Context<Self>) -> Div {
        let t = &words(cx).common.websites;
        let p = palette(cx);
        let page = h_flex().flex_1().min_h_0().items_stretch().bg(p.canvas);
        if self.sites.is_empty() {
            return page.when(!self.running(), |v| v.child(empty(&t.title, &t.empty, cx)));
        }
        let pictures = match &self.full {
            Some(full) => self.enlarged(full, cx).into_any_element(),
            None => div()
                .id("website-gallery")
                .size_full()
                .overflow_y_scrollbar()
                .child(self.pictures(win, cx))
                .into_any_element(),
        };
        page.child(div().flex_1().min_w_0().h_full().child(pictures))
            .child(div().flex_none().w(HAIR).bg(p.line))
            .child(self.about_site(cx))
    }

    fn pictures(&self, win: &Window, cx: &Context<Self>) -> Div {
        let t = &words(cx).common.websites;
        let seen = win.viewport_size();
        let taken = self.sites.iter().filter(|s| s.captured.is_some()).count();
        let across = across(
            seen.width.as_f32() - 212. - 304. - 48.,
            seen.height.as_f32() - 52. - 120.,
            [taken, self.sites.len() - taken],
        ) as u16;
        let shelf = |title: &str, shown: bool| {
            let tiles: Vec<_> = self
                .sites
                .iter()
                .enumerate()
                .filter(|(_, site)| site.captured.is_some() == shown)
                .map(|(ix, site)| self.site_tile(ix, site, cx))
                .collect();
            (!tiles.is_empty()).then(|| {
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .px(px(7.))
                            .gap_2()
                            .child(caption(title, cx))
                            .child(count(tiles.len(), cx)),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(across)
                            .gap_x_3()
                            .gap_y_4()
                            .children(tiles),
                    )
            })
        };
        v_flex()
            .w_full()
            .px_5()
            .py_5()
            .gap_6()
            .children(shelf(&t.states["captured"], true))
            .children(shelf(&t.states["pending"], false))
    }

    /// One address as a picture of itself, over its name.
    fn site_tile(&self, ix: usize, site: &Site, cx: &Context<Self>) -> Div {
        let t = &words(cx).common.websites;
        let p = palette(cx);
        let active = self.site.as_ref() == Some(&site.url);
        let state = &t.states[&site.state];
        let group = SharedString::from(format!("site-{ix}"));
        let picture = self.thumbnails.get(&site.url).map(|v| v.1.clone());
        let face = div()
            .w_full()
            .aspect_ratio(SHAPE)
            .rounded(px(CORNER))
            .bg(p.sheet)
            .map(|v| match picture {
                Some(picture) => v
                    .shadow(page_shadow(false))
                    .group_hover(group.clone(), |v| v.shadow(page_shadow(true)))
                    .child(
                        img(picture)
                            .size_full()
                            .rounded(px(CORNER))
                            .object_fit(ObjectFit::Cover),
                    ),
                // Nothing was photographed, or it is still being read.
                None => v
                    .border(HAIR)
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Globe).large().text_color(p.secondary)),
            });
        let second = match &site.captured {
            Some(time) => stamp(time),
            None => state.clone(),
        };
        let url = site.url.clone();
        let saved = site.captured.is_some();
        v_flex()
            .relative()
            .group(group)
            .min_w_0()
            .gap_1()
            .pb_1()
            .child(framed(face, CORNER, active, cx))
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .px_2()
                    .items_center()
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(site.host().to_owned()),
                    )
                    .child(
                        h_flex()
                            .max_w_full()
                            .gap_1p5()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(dot(self.state_color(site, cx)).size(px(6.)))
                            .child(div().min_w_0().truncate().child(second)),
                    ),
            )
            .child(
                press(
                    ("site", ix),
                    CORNER,
                    active,
                    format!("{}. {state}", site.url),
                    cx,
                )
                .on_click(cx.listener(move |s, event: &ClickEvent, _, cx| {
                    s.site = Some(url.clone());
                    if saved && event.click_count() > 1 {
                        s.enlarge(url.clone(), cx);
                    }
                    cx.notify();
                })),
            )
    }

    /// One picture as large as the page, with the way to the ones beside it.
    fn enlarged(&self, full: &Full, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.common.websites;
        let p = palette(cx);
        let saved: Vec<_> = self.sites.iter().filter(|s| s.captured.is_some()).collect();
        let at = saved.iter().position(|s| s.url == full.url).unwrap_or(0);
        let step = |id: &'static str, icon, hint: &str, to: Option<&&Site>| {
            let to = to.map(|site| site.url.clone());
            plain(id)
                .small()
                .icon(Icon::new(icon).small())
                .accessibility_label(hint.to_owned())
                .tooltip(hint.to_owned())
                .disabled(to.is_none())
                .on_click(cx.listener(move |s, _, _, cx| {
                    if let Some(url) = to.clone() {
                        s.enlarge(url, cx);
                    }
                }))
        };
        let before = at.checked_sub(1).and_then(|at| saved.get(at));
        // The small one stands in while the whole one is read.
        let small = self.thumbnails.get(&full.url).map(|v| &v.1);
        let picture = full.image.as_ref().or(small).cloned();
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(
                        plain("close-preview")
                            .small()
                            .icon(Icon::new(IconName::ChevronLeft).small())
                            .label(t.close.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.close_picture(cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_center()
                            .text_color(p.secondary)
                            .child(azdocs::labels::fill(
                                &t.count_progress,
                                &[("completed", &(at + 1)), ("total", &saved.len())],
                            )),
                    )
                    .child(step(
                        "previous-picture",
                        IconName::ChevronLeft,
                        &w.gpui.gallery_page.previous,
                        before,
                    ))
                    .child(step(
                        "next-picture",
                        IconName::ChevronRight,
                        &w.gpui.gallery_page.next,
                        saved.get(at + 1),
                    )),
            )
            .child(
                div()
                    .id("full-picture")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(
                        picture
                            .map(|picture| img(picture).size_full().object_fit(ObjectFit::Contain)),
                    ),
            )
    }

    /// What is known of the picked address, and what can be done with it.
    fn about_site(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.common.websites;
        let p = palette(cx);
        let sample = self.estate.path.is_none();
        let picked = self
            .sites
            .iter()
            .find(|s| Some(&s.url) == self.site.as_ref());
        let mut body = v_flex();
        if let Some(site) = picked {
            let state = &t.states[&site.state];
            let mut facts = vec![setting(
                &w.common.columns.status,
                h_flex()
                    .gap_1p5()
                    .child(dot(self.state_color(site, cx)))
                    .child(div().truncate().child(state.clone())),
            )];
            let fact = |name: &str, value: String| {
                v_flex()
                    .py_2()
                    .gap_0p5()
                    .child(quiet(name, cx))
                    .child(div().whitespace_normal().child(value))
                    .into_any_element()
            };
            if let Some(time) = &site.captured {
                facts.push(fact(&t.capture_time, stamp(time)));
            }
            // The time of the picture says it, unless a later attempt failed.
            if let Some(time) = &site.attempted
                && site.captured.as_ref() != Some(time)
            {
                facts.push(fact(&w.gpui.gallery_page.attempted, stamp(time)));
            }
            if let Some(url) = &site.landed
                && *url != site.url
            {
                facts.push(fact(&t.final_url, url.clone()));
            }
            if let Some(renderer) = &site.renderer {
                facts.push(fact(&t.renderer, renderer.clone()));
            }
            if let Some(row) = self.estate.row_index(&site.resource) {
                let resource = &self.estate.rows[row].resource;
                let owner = self.owner.clone();
                let id = resource.id.clone();
                facts.push(
                    v_flex()
                        .py_2()
                        .gap_0p5()
                        .items_start()
                        .child(quiet(&w.common.columns.resource, cx))
                        .child(
                            Button::new("site-resource")
                                .ghost()
                                .small()
                                .max_w_full()
                                .ml(px(-8.))
                                .text_color(p.accent)
                                .icon(Icon::new(IconName::ArrowUpRight).small())
                                .child(div().truncate().child(resource.name.clone()))
                                .on_click(move |_, win, cx| {
                                    let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
                                }),
                        )
                        .into_any_element(),
                );
            }
            body = body
                .child(heading(site.host(), &site.url, cx))
                .child(group(cx).child(rows(facts, (0., 0.), cx)))
                .when_some(site.error.clone(), |v, error| {
                    v.child(
                        v_flex()
                            .px_3()
                            .gap_1()
                            .child(caption(&t.failure_detail, cx))
                            .child(
                                div()
                                    .whitespace_normal()
                                    .text_color(p.danger_text)
                                    .child(error),
                            )
                            .when(site.captured.is_some(), |v| {
                                v.child(quiet(&t.previous_image, cx))
                            }),
                    )
                });
            let mut acts = v_flex().gap_2();
            if site.captured.is_some() {
                let (view, save) = (site.url.clone(), site.url.clone());
                acts = acts
                    .child(
                        plain("view-site")
                            .w_full()
                            .label(t.view.clone())
                            .disabled(self.full.is_some())
                            .on_click(cx.listener(move |s, _, _, cx| s.enlarge(view.clone(), cx))),
                    )
                    .child(
                        plain("save-site")
                            .w_full()
                            .label(t.save.clone())
                            .disabled(self.running())
                            .on_click(cx.listener(move |s, _, win, cx| {
                                s.save_picture(save.clone(), win, cx)
                            })),
                    );
            }
            if site.ready {
                let url = site.url.clone();
                acts = acts.child(
                    plain("capture-site")
                        .w_full()
                        .disabled(self.running())
                        .label(if site.captured.is_some() {
                            t.refresh.clone()
                        } else {
                            t.capture.clone()
                        })
                        .on_click(cx.listener(move |s, _, win, cx| {
                            s.capture(false, Some(url.clone()), win, cx)
                        })),
                );
            }
            body = body.child(acts);
        }
        let foot = v_flex()
            .child(quiet(
                if sample {
                    &w.gpui.gallery_page.sample
                } else {
                    &t.detail
                },
                cx,
            ))
            .child(
                plain("retry-sites")
                    .w_full()
                    .disabled(self.running() || sample)
                    .label(t.retry_all.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.capture(true, None, win, cx))),
            )
            .child(
                primary("all-sites")
                    .w_full()
                    .disabled(self.running() || !self.sites.iter().any(|site| site.ready))
                    .label(t.capture_all.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.capture(false, None, win, cx))),
            );
        column("site-options", body, foot, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::across;
    use core::prelude::v1::test;

    #[test]
    fn unit_gallery_shows_everything_at_once_when_it_can() {
        // Thirteen sites in a very large window: large pictures, all in view.
        assert_eq!(across(2600., 1565., [10, 3]), 5);
        // A few sites are never larger than a picture reads well at.
        assert_eq!(across(2600., 1565., [2, 0]), 5);
        // Too many to fit, so the page scrolls and the tiles keep their size.
        assert_eq!(across(816., 680., [10, 3]), 2);
        assert_eq!(across(1500., 680., [90, 0]), 4);
    }
}
