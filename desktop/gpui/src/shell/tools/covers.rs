//! The pictures on the Reports & IaC page. Each is drawn by the library from what the
//! export itself would say, so what is picked is what is written.
use super::*;
use azdocs::diagram::{DiagramScope, png};
use azdocs::report::{
    ReportContext, ReportDepth, ReportKind, ReportScope,
    branding::BrandingContext,
    preview::{self, Subject},
    theme::{DEFAULT_THEME, ThemePack},
};
use std::collections::HashMap;

/// Pixels to a unit of a drawing, before `Sitter::detail`. A page is 794 units wide and a sheet 1200.
const PAGE_SCALE: f32 = 0.8;
const SLIDE_SCALE: f32 = 1.0;
const SHEET_SCALE: f32 = 0.75;

/// A theme that can be chosen.
pub(super) struct Style {
    pub name: String,
    pub title: String,
}

pub(super) fn styles(branding: &azdocs::config::BrandingConfig) -> Vec<Style> {
    let Ok(pack) = ThemePack::load() else {
        return vec![];
    };
    pack.names()
        .into_iter()
        .filter_map(|name| {
            let tokens = pack
                .resolve(name, &branding.primary_color, &branding.accent_color)
                .ok()?;
            Some(Style {
                name: name.to_owned(),
                title: if tokens.title.is_empty() {
                    humanize(name)
                } else {
                    tokens.title
                },
            })
        })
        .collect()
}

/// A drawn picture, by what it is of. A workbook has one for every paper.
pub(super) type Pictures = HashMap<(Preset, Paper), Arc<Image>>;
type Drawn = Vec<((Preset, Paper), Vec<u8>)>;

/// All that the pictures depend on.
pub(super) struct Sitter {
    database: PathBuf,
    snapshot: crate::data::Snapshot,
    subscriptions: usize,
    subscription: Option<String>,
    group: Option<String>,
    severity: Option<SeverityArg>,
    depth: ReportDepth,
    branding: BrandingContext,
    detail: f32,
}

impl Sitter {
    pub fn new(
        e: &Estate,
        doc: &ConfigDocument,
        job: &jobs::Export,
        theme: Option<String>,
        detail: u8,
    ) -> Option<Self> {
        let (subscription, group) = job.scope(e);
        let mut config = doc
            .for_snapshot(&e.snapshot().tenant)
            .map(|config| config.branding)
            .unwrap_or_else(|_| doc.values.branding.clone());
        if let Some(theme) = theme {
            config.theme = theme;
        }
        let base = doc.source.as_deref().and_then(|path| path.parent());
        // The export says what is wrong with the settings. A picture without
        // the logo is still a picture.
        let branding = BrandingContext::resolve(&config, base)
            .or_else(|_| {
                config.logo = None;
                config.font_dir = None;
                BrandingContext::resolve(&config, base)
            })
            .ok()?;
        Some(Self {
            database: e.database.clone(),
            snapshot: e.snapshot().clone(),
            subscriptions: if subscription.is_some() {
                1
            } else {
                e.subscriptions.len()
            },
            subscription,
            group,
            severity: job.severity,
            depth: if job.everything {
                ReportDepth::Everything
            } else {
                ReportDepth::Overview
            },
            branding,
            detail: f32::from(detail),
        })
    }

    fn store(&self) -> Option<Store> {
        let store = Store::open_read_only(&self.database).ok()?;
        Some(store.with_tenant(Some(&self.snapshot.tenant)))
    }

    /// Every report in every format.
    pub fn covers(&self) -> Drawn {
        let created_at = self
            .store()
            .and_then(|store| store.get_snapshot(&self.snapshot.id).ok())
            .map_or_else(
                || self.snapshot.date.clone(),
                |snapshot| snapshot.created_at.to_rfc3339(),
            );
        let subject = Subject {
            created_at: &created_at,
            subscriptions: self.subscriptions,
        };
        let draw = |item: Preset| {
            let Some(report) = item.report() else {
                return vec![];
            };
            Paper::ALL
                .into_iter()
                .filter_map(|paper| {
                    let (kind, scale) = match paper {
                        Paper::Pdf => (preview::Paper::Pdf, PAGE_SCALE),
                        Paper::Word => (preview::Paper::Word, PAGE_SCALE),
                        Paper::PowerPoint => (preview::Paper::PowerPoint, SLIDE_SCALE),
                    };
                    let svg = preview::cover(
                        &self.branding,
                        ReportKind::from(report),
                        self.depth,
                        kind,
                        subject,
                    );
                    Some((
                        (item, paper),
                        png::from_svg(&svg, scale * self.detail).ok()?,
                    ))
                })
                .collect::<Vec<_>>()
        };
        std::thread::scope(|scope| {
            let drawing = Preset::REPORTS.map(|item| scope.spawn(move || draw(item)));
            drawing
                .into_iter()
                .filter_map(|thread| thread.join().ok())
                .flatten()
                .collect()
        })
    }

    /// The first sheet of each workbook. They show the estate, so they need it.
    pub fn sheets(&self) -> Drawn {
        let Some(store) = self.store() else {
            return vec![];
        };
        let scope = ReportScope {
            subscription: self.subscription.clone(),
            resource_group: self.group.clone(),
            min_severity: self.severity.map(Into::into),
        };
        let id = &self.snapshot.id;
        let data = ReportContext::build_scoped(&store, id, &scope, false)
            .map(|report| preview::workbook(&report, &self.branding));
        let scope = DiagramScope {
            subscription: self.subscription.clone(),
            resource_group: self.group.clone(),
        };
        let diagram = preview::diagrams(&store, id, &scope, &self.branding);
        [(Preset::Data, data), (Preset::Diagram, diagram)]
            .into_iter()
            .filter_map(|(item, svg)| {
                let png = png::from_svg(&svg.ok()?, SHEET_SCALE * self.detail).ok()?;
                Some(((item, Paper::Pdf), png))
            })
            .collect()
    }
}

impl Tools {
    /// The theme to pass on, when it is not simply the configured one. A
    /// configuration can name a theme that is no longer there.
    pub(super) fn theme(&self) -> Option<String> {
        self.export.theme.clone().or_else(|| {
            let known = |name: &str| self.themes.iter().any(|style| style.name == name);
            (!known(&self.configured) && known(DEFAULT_THEME)).then(|| DEFAULT_THEME.to_owned())
        })
    }

    /// Draw the pictures again after something they show has changed. The old
    /// ones stay until the new ones are there.
    pub(super) fn draw(&mut self, cx: &mut Context<Self>) {
        if self.route != Route::Exports {
            self.drawing = None;
            return;
        }
        let Some(sitter) = self.document.as_ref().and_then(|doc| {
            Sitter::new(&self.estate, doc, &self.export, self.theme(), self.detail)
        }) else {
            return;
        };
        let sitter = Arc::new(sitter);
        self.drawing = Some(cx.spawn(async move |this, cx| {
            for part in [Sitter::covers, Sitter::sheets] {
                let sitter = sitter.clone();
                let drawn = cx
                    .background_spawn(async move {
                        let work = move || part(&sitter);
                        // As in `run`: tests keep to one thread.
                        if cfg!(test) {
                            work()
                        } else {
                            crate::work::deep(work)
                        }
                    })
                    .await;
                let shown = this.update(cx, |s, cx| {
                    s.pictures.extend(drawn.into_iter().map(|(of, bytes)| {
                        (of, Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
                    }));
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Source;

    #[core::prelude::v1::test]
    fn unit_sample_has_a_picture_of_each_workbook() {
        let labels = azdocs::labels::Labels::builtin().unwrap();
        let sample = Estate::load(Source::default(), &labels).unwrap();
        assert_eq!(sample.path, None);
        let doc = ConfigDocument::parse("", None).unwrap();
        let sitter = Sitter::new(&sample, &doc, &jobs::Export::default(), None, 1).unwrap();

        let drawn: Vec<_> = sitter.sheets().into_iter().map(|(of, _)| of).collect();

        assert!(drawn == [(Preset::Data, Paper::Pdf), (Preset::Diagram, Paper::Pdf)]);
    }
}
