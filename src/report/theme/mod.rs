//! Themes are data. Built-in themes are TOML files in `data/themes/`, embedded
//! via `include_dir` and overridable from `<config dir>/azdocs/themes/` — the
//! same shape as the query pack and `display_names.toml`.
//!
//! A theme file supplies *values*: colours (as expressions over the branding
//! palette), a type scale, and a choice from a closed set of layout
//! strategies. Every emitter implements each strategy once and branches only
//! on those values, so adding a theme is a new TOML file, never new Rust.

pub mod color;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};

use crate::error::ThemeError;
use color::{ColorVars, Rgb};

static BUILTIN_THEMES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/data/themes");

/// The theme used when `[branding] theme` is unset.
pub const DEFAULT_THEME: &str = "azure";

/// `<platform config dir>/azdocs/themes`, the drop-in directory for user
/// themes (same pattern as `querypack::loader::user_queries_dir`).
pub fn user_themes_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "azdocs").map(|dirs| dirs.config_dir().join("themes"))
}

// ---------------------------------------------------------------- schema ----

/// One theme as parsed from TOML. Palette fields hold *expressions* until
/// [`ThemeSpec::resolve`] turns them into literal `#rrggbb`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeSpec {
    /// Display name where a theme is offered by name, as in the desktop's
    /// export picker. Empty falls back to the file stem.
    pub title: String,
    pub description: String,
    pub palette: Palette,
    pub typography: Typography,
    pub layout: Layout,
}

/// Colour roles. Holds expressions before [`ThemeSpec::resolve`] and literal
/// `#rrggbb` after; see [`color::resolve`] for the expression syntax.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Palette {
    pub primary: String,
    pub primary_dark: String,
    pub primary_tint: String,
    pub accent: String,
    pub accent_tint: String,
    /// Text drawn on a `primary` fill.
    pub on_primary: String,
    /// Cover band/block background and its text.
    pub band: String,
    pub on_band: String,
    pub ink: String,
    pub muted: String,
    pub rule: String,
    pub surface: String,
    /// Alternating table row fill; only used when `layout.zebra_rows`.
    pub zebra: String,
    /// The rounded panels that charts, short lists and tables sit on.
    pub card: String,
    /// Bars in single-series charts, and the track behind every bar.
    pub bar: String,
    pub bar_track: String,
    /// Bars in charts split by service family, one colour per family.
    pub series: SeriesPalette,
    /// The resource-locations world map.
    pub map: MapPalette,
    pub severity: Severity,
    /// Outcomes: a policy that passed, a control that failed.
    pub status: StatusPalette,
    /// Cover artwork colours, one set per report and one for the appendix.
    pub covers: CoverPalettes,
    /// The HTML surfaces' `prefers-color-scheme: dark` remap. Expressions
    /// may name any light field (`$surface`, `$ink`, ...); the defaults derive
    /// everything from the light palette so a theme need not spell it out.
    pub dark: DarkPalette,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DarkPalette {
    pub surface: String,
    pub ink: String,
    pub muted: String,
    pub rule: String,
    pub tint: String,
    pub zebra: String,
    /// Links and highlights on the dark surface; must stay readable there,
    /// which is why the default lifts the accent rather than reusing it.
    pub accent: String,
}

impl Default for DarkPalette {
    fn default() -> Self {
        Self {
            surface: "darken($surface, 0.92)".to_owned(),
            // Pure white on near-black glares; a touch of the paper colour
            // gives the same warm off-white the light palette's ink sits on.
            ink: "mix(readable_on($dark_surface), $surface, 0.12)".to_owned(),
            muted: "mix($dark_ink, $dark_surface, 0.45)".to_owned(),
            rule: "mix($dark_ink, $dark_surface, 0.78)".to_owned(),
            tint: "lighten($dark_surface, 0.05)".to_owned(),
            zebra: "lighten($dark_surface, 0.04)".to_owned(),
            accent: "lighten($accent, 0.35)".to_owned(),
        }
    }
}

/// One colour per service family in family-split charts. Expressions may name
/// any light palette field, so a quiet theme can map them all to `$muted`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SeriesPalette {
    pub network: String,
    pub compute: String,
    pub data: String,
    pub identity: String,
    pub monitoring: String,
    pub integration: String,
    pub other: String,
}

impl Default for SeriesPalette {
    fn default() -> Self {
        let muted = || "$muted".to_owned();
        Self {
            network: muted(),
            compute: muted(),
            data: muted(),
            identity: muted(),
            monitoring: muted(),
            integration: muted(),
            other: muted(),
        }
    }
}

/// World map colours. Land is shaded from `land` in the north to
/// `land_south`; `marker_ring` draws a halo round each marker and may be empty
/// for none.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MapPalette {
    pub sea: String,
    pub land: String,
    pub land_south: String,
    pub coast: String,
    pub grid: String,
    pub marker: String,
    pub marker_ring: String,
    /// Leader lines from a displaced marker back to its region.
    pub leader: String,
}

impl Default for MapPalette {
    fn default() -> Self {
        Self {
            sea: "$zebra".to_owned(),
            land: "$rule".to_owned(),
            land_south: "$rule".to_owned(),
            coast: "$surface".to_owned(),
            grid: "$rule".to_owned(),
            marker: "$accent".to_owned(),
            marker_ring: String::new(),
            leader: "$muted".to_owned(),
        }
    }
}

/// Colours for outcomes. They always sit beside a word that says the same.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StatusPalette {
    pub pass: String,
    pub fail: String,
    pub unknown: String,
}

impl Default for StatusPalette {
    fn default() -> Self {
        Self {
            pass: "$primary".to_owned(),
            fail: "$accent".to_owned(),
            unknown: "$rule".to_owned(),
        }
    }
}

/// Which cover a sheet wears. Each report has its own, and the full report
/// opens its three parts with the colours of the part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    Infrastructure,
    Findings,
    Full,
    Appendix,
}

impl Tone {
    pub const ALL: [Self; 4] = [
        Self::Infrastructure,
        Self::Findings,
        Self::Full,
        Self::Appendix,
    ];

    /// Stable name, as the theme file and the virtual file names spell it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Infrastructure => "infrastructure",
            Self::Findings => "findings",
            Self::Full => "full",
            Self::Appendix => "appendix",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CoverPalettes {
    pub infrastructure: CoverColors,
    pub findings: CoverColors,
    pub full: CoverColors,
    pub appendix: CoverColors,
}

impl CoverPalettes {
    pub fn tone(&self, tone: Tone) -> &CoverColors {
        match tone {
            Tone::Infrastructure => &self.infrastructure,
            Tone::Findings => &self.findings,
            Tone::Full => &self.full,
            Tone::Appendix => &self.appendix,
        }
    }
}

/// What cover artwork may name as `{{cover_top}}` and so on: a background that
/// runs from top to bottom, and up to three sheets laid over it. The defaults
/// come from the band, so a theme that names none has one cover colour.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CoverColors {
    pub top: String,
    pub bottom: String,
    pub sheet_1: String,
    pub sheet_2: String,
    pub sheet_3: String,
}

impl Default for CoverColors {
    fn default() -> Self {
        Self {
            top: "$band".to_owned(),
            bottom: "darken($band, 0.4)".to_owned(),
            sheet_1: "lighten($band, 0.12)".to_owned(),
            sheet_2: "lighten($band, 0.26)".to_owned(),
            sheet_3: "lighten($band, 0.42)".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Severity {
    pub high: SeverityColors,
    pub medium: SeverityColors,
    pub low: SeverityColors,
    pub info: SeverityColors,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SeverityColors {
    pub text: String,
    pub fill: String,
    /// The strong colour of a bar, dot or cell. Empty takes `text`.
    pub mark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Typography {
    /// Display family used by covers, headings and prominent figures.
    pub serif: String,
    /// Working families used by the PDF and HTML; they must be loadable by the
    /// PDF font book (vendored or supplied via `[branding] font_dir`).
    pub sans: String,
    pub mono: String,
    /// DOCX resolves fonts by name on the reader's machine and cannot embed
    /// them, so these default to families that ship with Office everywhere.
    pub docx_serif: String,
    pub docx_sans: String,
    pub docx_mono: String,
    pub base_pt: f32,
    pub small_pt: f32,
    pub table_pt: f32,
    pub table_header_pt: f32,
    pub title_pt: f32,
    pub subtitle_pt: f32,
    pub h1_pt: f32,
    pub h2_pt: f32,
    pub h3_pt: f32,
    pub stat_value_pt: f32,
    pub stat_label_pt: f32,
    pub line_height: f32,
    /// Weight of headings and key figures, and of a cover title. Faces are
    /// chosen by weight, so a family without one takes its nearest.
    pub heading_weight: u16,
    pub title_weight: u16,
    /// Letter spacing of a cover title in ems; large type sets tighter.
    pub title_tracking_em: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub cover: CoverStyle,
    pub table: TableStyle,
    pub stat: StatStyle,
    pub heading_numbering: bool,
    pub zebra_rows: bool,
    pub rule_pt: f32,
    pub radius_pt: f32,
    pub table_inset_pt: f32,
    /// Height of the cover band/block, in points.
    pub cover_band_pt: f32,
    /// File name of an A4 portrait SVG drawn full-bleed behind the cover, from
    /// `data/themes/backgrounds/` or `<config dir>/azdocs/themes/backgrounds/`.
    /// Empty keeps the strategy's own fills. It replaces the `band` fill, so it
    /// must carry `on_band` text.
    pub cover_background: String,
    /// File name of a 16:9 SVG from the same places, behind the covers and
    /// headline figures of a presentation. It must carry `on_band` text at its
    /// lower left. Empty fills those with `band`.
    pub slide_background: String,
}

/// Cover strategies. Every emitter implements all of them; a theme picks one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoverStyle {
    /// Colour band across the top, content left-aligned below it.
    Band,
    /// Full-bleed colour block with reversed-out title.
    Block,
    /// Full-bleed artwork with a large title in its lower half, and a sheet
    /// of the same artwork opening each part of the full report.
    Poster,
}

/// Table header/body strategies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TableStyle {
    /// Filled `primary` header with `on_primary` text, full grid.
    SolidHeader,
    /// Tinted header, horizontal rules only.
    Banded,
    /// On a rounded panel: a quiet header and a hairline above each row.
    Card,
}

/// Summary-statistic strategies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StatStyle {
    /// Tinted card with an accent top rule.
    Card,
    /// Hairline-outlined box.
    Outline,
    /// No box: value over label.
    Bare,
}

// -------------------------------------------------------------- defaults ----

impl Default for Palette {
    fn default() -> Self {
        Self {
            primary: "#1d1d1f".to_owned(),
            primary_dark: "#1d1d1f".to_owned(),
            primary_tint: "#f5f5f7".to_owned(),
            accent: "$primary".to_owned(),
            accent_tint: "lighten($primary, 0.9)".to_owned(),
            on_primary: "#ffffff".to_owned(),
            band: "#0b56dc".to_owned(),
            on_band: "#ffffff".to_owned(),
            ink: "#1d1d1f".to_owned(),
            muted: "#606065".to_owned(),
            rule: "#dcdce0".to_owned(),
            surface: "#ffffff".to_owned(),
            zebra: "#f5f5f7".to_owned(),
            card: "$zebra".to_owned(),
            bar: "$muted".to_owned(),
            bar_track: "$zebra".to_owned(),
            series: SeriesPalette::default(),
            map: MapPalette::default(),
            severity: Severity::default(),
            status: StatusPalette::default(),
            covers: CoverPalettes::default(),
            dark: DarkPalette::default(),
        }
    }
}

impl Default for Severity {
    fn default() -> Self {
        Self {
            high: SeverityColors::new("#c0000e", "#ffe6e5"),
            medium: SeverityColors::new("#9c4100", "#ffeed6"),
            low: SeverityColors::new("#0060bf", "#e2effd"),
            info: SeverityColors::new("#606065", "#ececef"),
        }
    }
}

impl Default for SeverityColors {
    fn default() -> Self {
        Self::new("#606065", "#ececef")
    }
}

impl SeverityColors {
    fn new(text: &str, fill: &str) -> Self {
        Self {
            text: text.to_owned(),
            fill: fill.to_owned(),
            mark: String::new(),
        }
    }
}

impl Severity {
    /// Colours for a finding severity, or `None` for a level no theme defines.
    pub fn level(&self, name: &str) -> Option<&SeverityColors> {
        match name {
            "high" => Some(&self.high),
            "medium" => Some(&self.medium),
            "low" => Some(&self.low),
            "info" => Some(&self.info),
            _ => None,
        }
    }
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            serif: "Inter".to_owned(),
            sans: "Inter".to_owned(),
            mono: "IBM Plex Mono".to_owned(),
            docx_serif: "Arial".to_owned(),
            docx_sans: "Arial".to_owned(),
            docx_mono: "Courier New".to_owned(),
            base_pt: 11.0,
            small_pt: 9.0,
            table_pt: 9.0,
            table_header_pt: 9.0,
            title_pt: 32.0,
            subtitle_pt: 14.0,
            h1_pt: 20.0,
            h2_pt: 15.0,
            h3_pt: 12.0,
            stat_value_pt: 22.0,
            stat_label_pt: 9.0,
            line_height: 1.45,
            heading_weight: 400,
            title_weight: 400,
            title_tracking_em: 0.0,
        }
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            cover: CoverStyle::Poster,
            table: TableStyle::Card,
            stat: StatStyle::Bare,
            heading_numbering: false,
            zebra_rows: false,
            rule_pt: 0.5,
            radius_pt: 3.0,
            table_inset_pt: 6.0,
            cover_band_pt: 0.0,
            cover_background: String::new(),
            slide_background: String::new(),
        }
    }
}

// ------------------------------------------------------------- resolution ----

/// A theme with every palette expression resolved to `#rrggbb`. Built once and
/// carried on `BrandingContext`; emitters read it and never re-derive colours.
#[derive(Debug, Clone, Serialize)]
pub struct ThemeTokens {
    pub name: String,
    pub title: String,
    pub description: String,
    pub palette: Palette,
    pub typography: Typography,
    pub layout: Layout,
    /// `layout.cover_background` with its `{{field}}` placeholders filled from
    /// the resolved palette, once per tone. Empty when the theme names no
    /// artwork. The name alone travels to the Typst template.
    #[serde(skip)]
    pub cover_art: BTreeMap<Tone, String>,
    /// `layout.slide_background`, likewise.
    #[serde(skip)]
    pub slide_art: BTreeMap<Tone, String>,
}

impl ThemeTokens {
    /// The artwork behind a cover or part opener of this tone.
    pub fn art(&self, tone: Tone) -> Option<&str> {
        self.cover_art.get(&tone).map(String::as_str)
    }
}

impl ThemeSpec {
    /// Resolve palette expressions against the branding colours, which must
    /// already be validated `#rrggbb`.
    pub fn resolve(
        &self,
        name: &str,
        primary: &str,
        accent: &str,
    ) -> Result<ThemeTokens, ThemeError> {
        let mut vars = ColorVars::new(
            Rgb::parse(primary).ok_or_else(|| branding_not_hex("primary", primary))?,
            Rgb::parse(accent).ok_or_else(|| branding_not_hex("accent", accent))?,
        );

        let p = &self.palette;
        // Light fields resolve in declaration order and each becomes a named
        // reference for the ones after it, then the dark block sees them all.
        let resolve_named = |vars: &mut ColorVars,
                             field: &str,
                             expr: &str,
                             name_as: &str|
         -> Result<String, ThemeError> {
            let hex = color::resolve(&format!("{name}: {field}"), expr, vars)?;
            if let Some(rgb) = Rgb::parse(&hex) {
                vars.named.insert(name_as.to_owned(), rgb);
            }
            Ok(hex)
        };
        let light = [
            ("primary", &p.primary),
            ("primary_dark", &p.primary_dark),
            ("primary_tint", &p.primary_tint),
            ("accent", &p.accent),
            ("accent_tint", &p.accent_tint),
            ("on_primary", &p.on_primary),
            ("band", &p.band),
            ("on_band", &p.on_band),
            ("ink", &p.ink),
            ("muted", &p.muted),
            ("rule", &p.rule),
            ("surface", &p.surface),
            ("zebra", &p.zebra),
            ("card", &p.card),
        ];
        let mut resolved: std::collections::BTreeMap<&str, String> = Default::default();
        for (field, expr) in light {
            let hex = resolve_named(&mut vars, &format!("palette.{field}"), expr, field)?;
            resolved.insert(field, hex);
        }
        let dark = [
            ("surface", &p.dark.surface),
            ("ink", &p.dark.ink),
            ("muted", &p.dark.muted),
            ("rule", &p.dark.rule),
            ("tint", &p.dark.tint),
            ("zebra", &p.dark.zebra),
            ("accent", &p.dark.accent),
        ];
        let mut dark_resolved: std::collections::BTreeMap<&str, String> = Default::default();
        for (field, expr) in dark {
            let hex = resolve_named(
                &mut vars,
                &format!("palette.dark.{field}"),
                expr,
                &format!("dark_{field}"),
            )?;
            dark_resolved.insert(field, hex);
        }
        let at = |field: &str, expr: &str| color::resolve(&format!("{name}: {field}"), expr, &vars);
        let severity = |field: &str, s: &SeverityColors| -> Result<SeverityColors, ThemeError> {
            let text = at(&format!("palette.severity.{field}.text"), &s.text)?;
            let mark = if s.mark.trim().is_empty() {
                text.clone()
            } else {
                at(&format!("palette.severity.{field}.mark"), &s.mark)?
            };
            Ok(SeverityColors {
                text,
                fill: at(&format!("palette.severity.{field}.fill"), &s.fill)?,
                mark,
            })
        };
        let cover = |field: &str, c: &CoverColors| -> Result<CoverColors, ThemeError> {
            let of = |part: &str, expr: &str| at(&format!("palette.covers.{field}.{part}"), expr);
            Ok(CoverColors {
                top: of("top", &c.top)?,
                bottom: of("bottom", &c.bottom)?,
                sheet_1: of("sheet_1", &c.sheet_1)?,
                sheet_2: of("sheet_2", &c.sheet_2)?,
                sheet_3: of("sheet_3", &c.sheet_3)?,
            })
        };
        // Empty stays empty: it is how an optional colour says "none".
        let optional = |field: &str, expr: &str| -> Result<String, ThemeError> {
            if expr.trim().is_empty() {
                Ok(String::new())
            } else {
                at(field, expr)
            }
        };
        let series = SeriesPalette {
            network: at("palette.series.network", &p.series.network)?,
            compute: at("palette.series.compute", &p.series.compute)?,
            data: at("palette.series.data", &p.series.data)?,
            identity: at("palette.series.identity", &p.series.identity)?,
            monitoring: at("palette.series.monitoring", &p.series.monitoring)?,
            integration: at("palette.series.integration", &p.series.integration)?,
            other: at("palette.series.other", &p.series.other)?,
        };
        let map = MapPalette {
            sea: at("palette.map.sea", &p.map.sea)?,
            land: at("palette.map.land", &p.map.land)?,
            land_south: at("palette.map.land_south", &p.map.land_south)?,
            coast: at("palette.map.coast", &p.map.coast)?,
            grid: at("palette.map.grid", &p.map.grid)?,
            marker: at("palette.map.marker", &p.map.marker)?,
            marker_ring: optional("palette.map.marker_ring", &p.map.marker_ring)?,
            leader: at("palette.map.leader", &p.map.leader)?,
        };
        let take = |map: &mut std::collections::BTreeMap<&str, String>, key: &str| {
            map.remove(key).unwrap_or_default()
        };

        Ok(ThemeTokens {
            name: name.to_owned(),
            title: self.title.clone(),
            description: self.description.clone(),
            palette: Palette {
                primary: take(&mut resolved, "primary"),
                primary_dark: take(&mut resolved, "primary_dark"),
                primary_tint: take(&mut resolved, "primary_tint"),
                accent: take(&mut resolved, "accent"),
                accent_tint: take(&mut resolved, "accent_tint"),
                on_primary: take(&mut resolved, "on_primary"),
                band: take(&mut resolved, "band"),
                on_band: take(&mut resolved, "on_band"),
                ink: take(&mut resolved, "ink"),
                muted: take(&mut resolved, "muted"),
                rule: take(&mut resolved, "rule"),
                surface: take(&mut resolved, "surface"),
                zebra: take(&mut resolved, "zebra"),
                card: take(&mut resolved, "card"),
                bar: at("palette.bar", &p.bar)?,
                bar_track: at("palette.bar_track", &p.bar_track)?,
                series,
                map,
                severity: Severity {
                    high: severity("high", &p.severity.high)?,
                    medium: severity("medium", &p.severity.medium)?,
                    low: severity("low", &p.severity.low)?,
                    info: severity("info", &p.severity.info)?,
                },
                status: StatusPalette {
                    pass: at("palette.status.pass", &p.status.pass)?,
                    fail: at("palette.status.fail", &p.status.fail)?,
                    unknown: at("palette.status.unknown", &p.status.unknown)?,
                },
                covers: CoverPalettes {
                    infrastructure: cover("infrastructure", &p.covers.infrastructure)?,
                    findings: cover("findings", &p.covers.findings)?,
                    full: cover("full", &p.covers.full)?,
                    appendix: cover("appendix", &p.covers.appendix)?,
                },
                dark: DarkPalette {
                    surface: take(&mut dark_resolved, "surface"),
                    ink: take(&mut dark_resolved, "ink"),
                    muted: take(&mut dark_resolved, "muted"),
                    rule: take(&mut dark_resolved, "rule"),
                    tint: take(&mut dark_resolved, "tint"),
                    zebra: take(&mut dark_resolved, "zebra"),
                    accent: take(&mut dark_resolved, "accent"),
                },
            },
            typography: self.typography.clone(),
            layout: self.layout.clone(),
            cover_art: BTreeMap::new(),
            slide_art: BTreeMap::new(),
        })
    }
}

fn branding_not_hex(field: &str, value: &str) -> ThemeError {
    ThemeError::Color {
        field: format!("branding.{field}_color"),
        expr: value.to_owned(),
        reason: "expected #rrggbb".to_owned(),
    }
}

impl Default for ThemeTokens {
    /// The default theme resolved against the default branding palette; used
    /// by emitters and tests that do not care about branding.
    fn default() -> Self {
        ThemePack::builtin()
            .and_then(|pack| pack.resolve(DEFAULT_THEME, "#0078d4", "#4da3e8"))
            .expect("the built-in default theme resolves against the default palette")
    }
}

// ----------------------------------------------------------------- loader ----

/// Built-in themes merged with user themes, keyed by name (the file stem).
#[derive(Debug, Default)]
pub struct ThemePack {
    themes: BTreeMap<String, ThemeSpec>,
    /// Cover artwork by file name, built-ins merged with user files.
    backgrounds: BTreeMap<String, String>,
}

impl ThemePack {
    /// Built-ins plus, when it exists, the user drop-in directory. A broken
    /// user theme is an error rather than a silent fallback: reports would
    /// otherwise render unbranded with no explanation.
    pub fn load() -> Result<Self, ThemeError> {
        let mut pack = Self::builtin()?;
        if let Some(dir) = user_themes_dir()
            && dir.is_dir()
        {
            pack.merge_dir(&dir)?;
        }
        Ok(pack)
    }

    pub fn builtin() -> Result<Self, ThemeError> {
        let mut pack = Self::default();
        for file in BUILTIN_THEMES.files() {
            let path = file.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let Some(source) = file.contents_utf8() else {
                continue;
            };
            let origin = format!("builtin:{}", path.display());
            let spec = parse(source, &origin)?;
            pack.themes.insert(stem(path), spec);
        }
        if let Some(dir) = BUILTIN_THEMES.get_dir(BACKGROUNDS_DIR) {
            for file in dir.files() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) != Some("svg") {
                    continue;
                }
                if let (Some(name), Some(source)) = (
                    path.file_name().and_then(|n| n.to_str()),
                    file.contents_utf8(),
                ) {
                    pack.backgrounds.insert(name.to_owned(), source.to_owned());
                }
            }
        }
        Ok(pack)
    }

    /// Load every `*.toml` in `dir`, and every `*.svg` in its `backgrounds/`,
    /// replacing same-named built-ins.
    pub fn merge_dir(&mut self, dir: &Path) -> Result<(), ThemeError> {
        let backgrounds = dir.join(BACKGROUNDS_DIR);
        if backgrounds.is_dir() {
            for path in files_with_extension(&backgrounds, "svg")? {
                let origin = path.display().to_string();
                let source =
                    std::fs::read_to_string(&path).map_err(|source| ThemeError::ReadDir {
                        path: origin,
                        source,
                    })?;
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    self.backgrounds.insert(name.to_owned(), source);
                }
            }
        }
        for path in files_with_extension(dir, "toml")? {
            let origin = path.display().to_string();
            let source = std::fs::read_to_string(&path).map_err(|source| ThemeError::ReadDir {
                path: origin.clone(),
                source,
            })?;
            self.themes.insert(stem(&path), parse(&source, &origin)?);
        }
        Ok(())
    }

    /// Resolve a theme by name and attach its cover artwork, filled from the
    /// resolved palette.
    pub fn resolve(
        &self,
        name: &str,
        primary: &str,
        accent: &str,
    ) -> Result<ThemeTokens, ThemeError> {
        let mut tokens = self.get(name)?.resolve(name, primary, accent)?;
        tokens.cover_art = self.artwork(name, &tokens.layout.cover_background, &tokens.palette)?;
        tokens.slide_art = self.artwork(name, &tokens.layout.slide_background, &tokens.palette)?;
        Ok(tokens)
    }

    /// One background file in the colours of every tone.
    fn artwork(
        &self,
        theme: &str,
        file: &str,
        palette: &Palette,
    ) -> Result<BTreeMap<Tone, String>, ThemeError> {
        if file.is_empty() {
            return Ok(BTreeMap::new());
        }
        let source = self
            .backgrounds
            .get(file)
            .ok_or_else(|| ThemeError::UnknownBackground {
                theme: theme.to_owned(),
                file: file.to_owned(),
                available: self
                    .backgrounds
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            })?;
        Tone::ALL
            .into_iter()
            .map(|tone| Ok((tone, fill_background(theme, file, source, palette, tone)?)))
            .collect()
    }
}

/// Built-in and user cover artwork live in this subdirectory of the themes.
const BACKGROUNDS_DIR: &str = "backgrounds";

/// Replace every `{{field}}` in cover artwork with that palette colour, so one
/// SVG follows the theme, the branding colours and the report it opens. An unknown field is an
/// error rather than a literal `{{...}}` left in the file.
fn fill_background(
    theme: &str,
    file: &str,
    source: &str,
    palette: &Palette,
    tone: Tone,
) -> Result<String, ThemeError> {
    let colors = palette_fields(palette, tone);
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after
            .find("}}")
            .ok_or_else(|| ThemeError::BackgroundPlaceholder {
                theme: theme.to_owned(),
                file: file.to_owned(),
                placeholder: after.chars().take(24).collect(),
            })?;
        let key = after[..end].trim();
        let color = colors
            .get(key)
            .ok_or_else(|| ThemeError::BackgroundPlaceholder {
                theme: theme.to_owned(),
                file: file.to_owned(),
                placeholder: key.to_owned(),
            })?;
        out.push_str(color);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The resolved light palette by field name, as cover artwork may name it.
///
/// `cover_foot_N` is where sheet N fades to: a solid blend with the cover's
/// base, so artwork needs no transparent gradient.
fn palette_fields(p: &Palette, tone: Tone) -> BTreeMap<&'static str, String> {
    let cover = p.covers.tone(tone);
    let foot = |sheet: &str| match (Rgb::parse(sheet), Rgb::parse(&cover.bottom)) {
        (Some(sheet), Some(base)) => sheet.mix(base, 0.3).to_hex(),
        _ => sheet.to_owned(),
    };
    let named = BTreeMap::from([
        ("cover_top", cover.top.as_str()),
        ("cover_bottom", cover.bottom.as_str()),
        ("cover_sheet_1", cover.sheet_1.as_str()),
        ("cover_sheet_2", cover.sheet_2.as_str()),
        ("cover_sheet_3", cover.sheet_3.as_str()),
        ("primary", p.primary.as_str()),
        ("primary_dark", p.primary_dark.as_str()),
        ("primary_tint", p.primary_tint.as_str()),
        ("accent", p.accent.as_str()),
        ("accent_tint", p.accent_tint.as_str()),
        ("on_primary", p.on_primary.as_str()),
        ("band", p.band.as_str()),
        ("on_band", p.on_band.as_str()),
        ("ink", p.ink.as_str()),
        ("muted", p.muted.as_str()),
        ("rule", p.rule.as_str()),
        ("surface", p.surface.as_str()),
        ("zebra", p.zebra.as_str()),
        ("card", p.card.as_str()),
    ]);
    let mut fields: BTreeMap<_, _> = named
        .into_iter()
        .map(|(key, value)| (key, value.to_owned()))
        .collect();
    fields.insert("cover_foot_1", foot(&cover.sheet_1));
    fields.insert("cover_foot_2", foot(&cover.sheet_2));
    fields.insert("cover_foot_3", foot(&cover.sheet_3));
    fields
}

/// Files in `dir` with one extension, sorted so two files claiming one name
/// resolve the same way on every platform.
fn files_with_extension(dir: &Path, extension: &str) -> Result<Vec<PathBuf>, ThemeError> {
    let entries = std::fs::read_dir(dir).map_err(|source| ThemeError::ReadDir {
        path: dir.display().to_string(),
        source,
    })?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| ThemeError::ReadDir {
            path: dir.display().to_string(),
            source,
        })?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some(extension) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

impl ThemePack {
    /// Theme names, sorted.
    pub fn names(&self) -> Vec<&str> {
        self.themes.keys().map(String::as_str).collect()
    }

    /// Look up a theme, reporting the available names when it is missing so a
    /// typo in `[branding] theme` corrects itself.
    pub fn get(&self, name: &str) -> Result<&ThemeSpec, ThemeError> {
        self.themes.get(name).ok_or_else(|| ThemeError::Unknown {
            name: name.to_owned(),
            available: self.names().join(", "),
        })
    }
}

fn parse(source: &str, origin: &str) -> Result<ThemeSpec, ThemeError> {
    toml::from_str(source).map_err(|source| ThemeError::Parse {
        path: origin.to_owned(),
        source: Box::new(source),
    })
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_builtin_themes_all_parse_and_resolve() {
        let pack = ThemePack::builtin().expect("built-in themes parse");

        assert!(
            pack.names().contains(&DEFAULT_THEME),
            "the default theme must ship: {:?}",
            pack.names()
        );
        for name in pack.names() {
            let tokens = pack
                .get(name)
                .unwrap()
                .resolve(name, "#0078d4", "#4da3e8")
                .unwrap_or_else(|e| panic!("theme {name} failed to resolve: {e}"));
            assert!(
                tokens.palette.primary.starts_with('#'),
                "theme {name} left an unresolved expression"
            );
            assert!(
                !tokens.description.is_empty(),
                "theme {name} needs a description"
            );
        }
    }

    #[test]
    fn unit_builtin_pack_ships_azure() {
        let pack = ThemePack::builtin().unwrap();

        assert_eq!(pack.names(), vec![DEFAULT_THEME]);
    }

    #[test]
    fn unit_builtin_cover_backgrounds_resolve_with_every_placeholder_filled() {
        let pack = ThemePack::builtin().unwrap();

        for name in pack.names() {
            let tokens = pack.resolve(name, "#0078d4", "#4da3e8").unwrap();
            assert_eq!(tokens.cover_art.len(), Tone::ALL.len(), "theme {name}");
            for svg in tokens.cover_art.values() {
                assert!(!svg.contains("{{"), "theme {name} left a placeholder");
            }
        }
    }

    #[test]
    fn unit_default_theme_gives_every_tone_its_own_cover() {
        let tokens = ThemeTokens::default();

        let distinct: std::collections::BTreeSet<_> = tokens.cover_art.values().collect();

        assert_eq!(distinct.len(), Tone::ALL.len());
        for tone in Tone::ALL {
            let art = tokens.art(tone).unwrap();
            assert!(art.contains(&tokens.palette.covers.tone(tone).top));
        }
    }

    #[test]
    fn unit_covers_take_the_band_when_a_theme_names_no_cover_colors() {
        let mut spec = ThemeSpec::default();
        spec.palette.band = "$primary".to_owned();

        let tokens = spec.resolve("t", "#123456", "#4da3e8").unwrap();

        assert_eq!(tokens.palette.covers.findings.top, "#123456");
        assert_eq!(tokens.palette.covers.full.top, "#123456");
    }

    #[test]
    fn unit_severity_mark_takes_the_text_color_when_a_theme_omits_it() {
        let tokens = ThemeSpec::default()
            .resolve("t", "#0078d4", "#4da3e8")
            .unwrap();

        let high = &tokens.palette.severity.high;
        assert_eq!(high.mark, high.text);
    }

    #[test]
    fn unit_resolve_reports_an_unknown_cover_background() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("art.toml"),
            "description = \"x\"\n[layout]\ncover = \"block\"\ncover_background = \"nope.svg\"\n",
        )
        .unwrap();
        let mut pack = ThemePack::builtin().unwrap();
        pack.merge_dir(dir.path()).unwrap();

        let err = pack.resolve("art", "#0078d4", "#4da3e8").unwrap_err();

        assert!(matches!(err, ThemeError::UnknownBackground { .. }), "{err}");
        assert!(err.to_string().contains("azdocs-sheets.svg"), "{err}");
    }

    #[test]
    fn unit_resolve_rejects_an_unknown_background_placeholder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(BACKGROUNDS_DIR)).unwrap();
        std::fs::write(
            dir.path().join(BACKGROUNDS_DIR).join("mine.svg"),
            "<svg fill=\"{{chartreuse}}\"/>",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("art.toml"),
            "description = \"x\"\n[layout]\ncover_background = \"mine.svg\"\n",
        )
        .unwrap();
        let mut pack = ThemePack::builtin().unwrap();
        pack.merge_dir(dir.path()).unwrap();

        let err = pack.resolve("art", "#0078d4", "#4da3e8").unwrap_err();

        assert!(err.to_string().contains("{{chartreuse}}"), "{err}");
    }

    #[test]
    fn unit_merge_dir_loads_user_cover_backgrounds() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(BACKGROUNDS_DIR)).unwrap();
        std::fs::write(
            dir.path().join(BACKGROUNDS_DIR).join("mine.svg"),
            "<svg fill=\"{{ band }}\"/>",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("art.toml"),
            "description = \"x\"\n[palette]\nband = \"#abcdef\"\n[layout]\ncover_background = \"mine.svg\"\n",
        )
        .unwrap();
        let mut pack = ThemePack::builtin().unwrap();
        pack.merge_dir(dir.path()).unwrap();

        let tokens = pack.resolve("art", "#0078d4", "#4da3e8").unwrap();

        assert_eq!(tokens.art(Tone::Findings), Some("<svg fill=\"#abcdef\"/>"));
    }

    #[test]
    fn unit_builtin_themes_keep_print_type_readable() {
        let pack = ThemePack::builtin().unwrap();

        for name in pack.names() {
            let typography = &pack.get(name).unwrap().typography;
            assert!(typography.base_pt >= 10.5, "theme {name} body type");
            assert!(typography.small_pt >= 8.5, "theme {name} small type");
            assert!(typography.table_pt >= 8.5, "theme {name} table type");
            assert!(typography.h3_pt >= 11.5, "theme {name} tertiary heading");
        }
    }

    #[test]
    fn unit_get_reports_available_names_for_unknown_theme() {
        let pack = ThemePack::builtin().unwrap();

        let err = pack.get("nope").unwrap_err();

        let message = err.to_string();
        assert!(message.contains("nope"), "{message}");
        assert!(message.contains(DEFAULT_THEME), "{message}");
    }

    #[test]
    fn unit_resolve_reserves_branding_color_for_the_accent_role() {
        let spec = ThemeSpec::default();

        let tokens = spec.resolve(DEFAULT_THEME, "#204060", "#80a0c0").unwrap();

        assert_eq!(tokens.palette.primary, "#1d1d1f");
        assert_eq!(tokens.palette.accent, "#204060");
        assert_eq!(tokens.palette.on_primary, "#ffffff");
    }

    #[test]
    fn unit_resolve_keeps_a_pale_brand_color_out_of_document_chrome() {
        let tokens = ThemeSpec::default()
            .resolve(DEFAULT_THEME, "#ffe066", "#4da3e8")
            .unwrap();

        assert_eq!(tokens.palette.primary, "#1d1d1f");
        assert_eq!(tokens.palette.accent, "#ffe066");
    }

    #[test]
    fn unit_resolve_rejects_an_unparseable_palette_expression() {
        let spec = ThemeSpec {
            palette: Palette {
                ink: "chartreuse".to_owned(),
                ..Palette::default()
            },
            ..ThemeSpec::default()
        };

        let err = spec.resolve("broken", "#0078d4", "#4da3e8").unwrap_err();

        assert!(err.to_string().contains("broken: palette.ink"), "{err}");
    }

    #[test]
    fn unit_parse_rejects_unknown_keys() {
        let err = parse("[layout]\nkover = \"band\"\n", "test").unwrap_err();

        assert!(matches!(err, ThemeError::Parse { .. }), "{err}");
    }

    #[test]
    fn unit_merge_dir_replaces_builtin_theme_by_file_stem() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("azure.toml"),
            "description = \"local override\"\n[layout]\ncover = \"band\"\n",
        )
        .unwrap();
        let mut pack = ThemePack::builtin().unwrap();

        pack.merge_dir(dir.path()).unwrap();

        let spec = pack.get("azure").unwrap();
        assert_eq!(spec.description, "local override");
        assert_eq!(spec.layout.cover, CoverStyle::Band);
    }

    #[test]
    fn unit_dark_palette_derives_from_light_when_theme_omits_it() {
        let tokens = ThemeSpec::default()
            .resolve("t", "#0078d4", "#4da3e8")
            .unwrap();
        let dark = &tokens.palette.dark;

        assert!(dark.surface.starts_with('#') && dark.surface != tokens.palette.surface);
        assert_ne!(
            dark.accent, tokens.palette.accent,
            "the accent is lifted for a dark surface"
        );
        assert!(dark.ink != dark.surface);
    }

    #[test]
    fn unit_dark_ink_is_readable_on_dark_surface() {
        let tokens = ThemeSpec::default()
            .resolve("t", "#0078d4", "#4da3e8")
            .unwrap();
        let surface = Rgb::parse(&tokens.palette.dark.surface).unwrap();
        let ink = Rgb::parse(&tokens.palette.dark.ink).unwrap();
        let accent = Rgb::parse(&tokens.palette.dark.accent).unwrap();

        assert!(
            ink.contrast(surface) >= 7.0,
            "ink {:?}",
            tokens.palette.dark
        );
        assert!(
            accent.contrast(surface) >= 3.0,
            "accent {:?}",
            tokens.palette.dark
        );
    }

    #[test]
    fn unit_dark_palette_expressions_can_name_light_fields() {
        let mut spec = ThemeSpec::default();
        spec.palette.dark.surface = "$primary_dark".into();
        spec.palette.dark.ink = "$surface".into();

        let tokens = spec.resolve("t", "#0078d4", "#4da3e8").unwrap();

        assert_eq!(tokens.palette.dark.surface, tokens.palette.primary_dark);
        assert_eq!(tokens.palette.dark.ink, tokens.palette.surface);
    }
}
