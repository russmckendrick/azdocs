//! Read only the literal colour tokens from the existing desktop design sheet.
//! A missing token fails at startup instead of silently creating a second palette.
use anyhow::{Context as _, Result};
use azdocs::labels::Labels;
use gpui_kit::{
    App, Global, Hsla, Rgba, Window, WindowBackgroundAppearance,
    component::{Theme, ThemeMode},
    px,
};
use std::{collections::HashMap, sync::Arc};

pub(crate) struct Words(pub Arc<Labels>);
impl Global for Words {}
pub(crate) fn words(cx: &App) -> &Labels {
    &cx.global::<Words>().0
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub graph_canvas: Hsla,
    pub grid: Hsla,
    pub node: Hsla,
    pub node_border: Hsla,
    pub kinds: [Hsla; 5],
    /// The covers of Bicep, Terraform and the Azure CLI.
    pub codes: [Hsla; 3],
    pub land: Hsla,
    pub coast: Hsla,
    pub south: Hsla,
    pub governance: Hsla,
    pub info: Hsla,
    pub sea: Hsla,
    pub canvas: Hsla,
    /// What a list or a table sits on, beside the grouped panels on the canvas.
    pub sheet: Hsla,
    pub panel: Hsla,
    pub popover: Hsla,
    /// The quiet fill: buttons, tracks, code.
    pub track: Hsla,
    pub text: Hsla,
    pub secondary: Hsla,
    /// The ring around a card.
    pub edge: Hsla,
    pub border: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    /// A neutral fill for the place or option that is on.
    pub selected: Hsla,
    /// The raised part of a segmented control.
    pub segment: Hsla,
    pub accent: Hsla,
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub fill_active: Hsla,
    /// A selected row: solid, with everything on it in `on_fill`.
    pub selection: Hsla,
    pub on_fill: Hsla,
    // Signals, for dots and meters. Words take the `_text` tone.
    pub danger: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger_text: Hsla,
    pub success_text: Hsla,
    pub warning_text: Hsla,
    pub neutral: Hsla,
    // Series that carry no signal.
    pub resources: Hsla,
    pub findings: Hsla,
    pub sidebar_glass: Hsla,
    pub sidebar: Hsla,
    pub sidebar_plain: Hsla,
    pub sidebar_muted: Hsla,
    pub sidebar_icon: Hsla,
}
impl Global for Palette {}

impl Palette {
    pub fn read(dark: bool) -> Result<Self> {
        let css = include_str!("../assets/tokens.css");
        let section = |selector: &str| {
            css.split_once(selector)
                .and_then(|(_, rest)| rest.split_once('}'))
                .map(|(body, _)| body)
                .context("desktop palette section")
        };
        let mut values = HashMap::new();
        for block in [
            ":root {",
            if dark {
                ":root[data-theme=\"dark\"] {"
            } else {
                ":root {"
            },
        ] {
            for line in section(block)?.lines() {
                if let Some((key, value)) = line.trim().split_once(": ")
                    && let Ok(colour) = Rgba::try_from(value.trim_end_matches(';'))
                {
                    values.insert(key, Hsla::from(colour));
                }
            }
        }
        let get = |key: &str| {
            values
                .get(key)
                .copied()
                .with_context(|| format!("desktop colour {key}"))
        };
        Ok(Self {
            graph_canvas: get("--graph-canvas")?,
            grid: get("--graph-grid")?,
            node: get("--graph-node-fill")?,
            node_border: get("--graph-node-border")?,
            kinds: [
                get("--kind-network")?,
                get("--kind-structure")?,
                get("--kind-data")?,
                get("--kind-identity")?,
                get("--kind-monitoring")?,
            ],
            codes: [
                get("--code-bicep")?,
                get("--code-terraform")?,
                get("--code-azcli")?,
            ],
            land: get("--map-land")?,
            coast: get("--map-coast")?,
            south: get("--map-land-south")?,
            governance: get("--az-governance")?,
            info: get("--az-info")?,
            sea: get("--map-sea")?,
            canvas: get("--az-canvas")?,
            sheet: get("--az-sheet")?,
            panel: get("--az-surface-1")?,
            popover: get("--az-popover")?,
            track: get("--az-surface-3")?,
            text: get("--az-text-primary")?,
            secondary: get("--az-text-secondary")?,
            edge: get("--az-edge")?,
            border: get("--az-border")?,
            line: get("--az-border-subtle")?,
            hover: get("--az-hover")?,
            selected: get("--az-selected")?,
            segment: get("--az-segment")?,
            accent: get("--az-primary")?,
            fill: get("--az-primary-fill")?,
            fill_hover: get("--az-primary-fill-hover")?,
            fill_active: get("--az-primary-fill-active")?,
            selection: get("--az-selection")?,
            on_fill: get("--az-on-primary")?,
            danger: get("--az-danger")?,
            success: get("--az-success")?,
            warning: get("--az-warning")?,
            danger_text: get("--az-danger-text")?,
            success_text: get("--az-success-text")?,
            warning_text: get("--az-warning-text")?,
            neutral: get("--az-neutral")?,
            resources: get("--az-resource")?,
            findings: get("--az-findings")?,
            sidebar_glass: get("--az-sidebar-glass")?,
            sidebar: get("--az-sidebar")?,
            sidebar_plain: get("--az-sidebar-plain")?,
            sidebar_muted: get("--az-sidebar-muted")?,
            sidebar_icon: get("--az-sidebar-icon")?,
        })
    }
}

/// The face the system draws its own windows in. Linux has no such promise, so
/// it gets the Inter that comes with the app.
pub(crate) const FONT: &str = if cfg!(any(target_os = "macos", windows)) {
    ".SystemUIFont"
} else {
    "Inter"
};

/// What the system can put behind the sidebar. The rest of the window is opaque.
pub(crate) fn material() -> WindowBackgroundAppearance {
    #[cfg(target_os = "macos")]
    return if crate::glass::available() {
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Blurred
    };
    // Earlier builds ignore the request and leave the window black behind.
    #[cfg(windows)]
    if windows_version::OsVersion::current().build >= 22621 {
        return WindowBackgroundAppearance::MicaBackdrop;
    }
    #[cfg(not(target_os = "macos"))]
    WindowBackgroundAppearance::Opaque
}

/// How solid the tint between that material and the sidebar's names is, in
/// percent. Empty is the level in the tokens. All windows share it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GlassOpacity(pub Option<u8>);

impl Global for GlassOpacity {}

impl GlassOpacity {
    pub(crate) fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    pub(crate) fn parse(text: &str) -> Self {
        Self(text.trim().parse().ok().filter(|v| *v <= 100))
    }

    fn over(self, tint: Hsla) -> Hsla {
        self.0.map_or(tint, |v| tint.alpha(f32::from(v) / 100.))
    }

    /// The level in use, whether chosen or not.
    pub(crate) fn percent(cx: &App) -> f32 {
        (sidebar_tint(cx).a * 100.).round()
    }
}

/// What to paint over the system's material.
pub(crate) fn sidebar_tint(cx: &App) -> Hsla {
    let p = palette(cx);
    let tint = match material() {
        WindowBackgroundAppearance::Opaque => return p.sidebar_plain,
        WindowBackgroundAppearance::Transparent => p.sidebar_glass,
        _ => p.sidebar,
    };
    GlassOpacity::get(cx).over(tint)
}

pub(crate) fn palette(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Appearance {
    Dark,
    Light,
    System,
}

impl Appearance {
    pub fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }
    pub fn apply(self, window: &mut Window, cx: &mut App) {
        let mode = match self {
            Self::Dark => ThemeMode::Dark,
            Self::Light => ThemeMode::Light,
            Self::System => window.appearance().into(),
        };
        let p =
            Palette::read(mode.is_dark()).expect("embedded desktop palettes are verified by tests");
        cx.set_global(p);
        Theme::change(mode, Some(window), cx);
        Theme::update(cx, |t| {
            t.font_family = FONT.into();
            // The toolkit's own steps then come out as 13px for running text and
            // controls, 11px for captions and 30px for a control's height.
            t.font_size = px(15.);
            // Larger than half a control, so buttons and fields are pills.
            t.radius = px(16.);
            t.radius_lg = px(18.);
            let c = &mut t.colors;
            // Also what the toolkit paints under the whole window, which has to
            // stay clear for the sidebar's material to show.
            c.background = p.panel;
            c.foreground = p.text;
            c.border = p.line;
            c.input = p.border;
            c.muted = p.track;
            c.muted_foreground = p.secondary;
            c.primary = p.fill;
            c.primary_foreground = p.on_fill;
            c.primary_hover = p.fill_hover;
            c.primary_active = p.fill_active;
            c.secondary = p.track;
            c.secondary_foreground = p.text;
            c.secondary_hover = p.selected;
            c.secondary_active = p.selected;
            c.ring = p.fill;
            c.caret = p.accent;
            c.selection = p.fill.opacity(0.3);
            c.link = p.accent;
            c.link_hover = p.accent;
            c.link_active = p.accent;
            c.accent = p.selected;
            c.accent_foreground = p.text;
            c.popover = p.popover;
            c.popover_foreground = p.text;
            c.accordion = p.panel;
            c.list = p.sheet;
            c.list_hover = p.hover;
            c.list_active = p.selected;
            c.list_active_border = p.selected;
            c.progress_bar = p.fill;
            c.switch = p.selected;
            c.switch_thumb = p.on_fill;
            c.slider_bar = p.fill;
            c.slider_thumb = p.on_fill;
            c.scrollbar = p.panel.opacity(0.);
            c.scrollbar_thumb = p.secondary.opacity(0.45);
            c.scrollbar_thumb_hover = p.secondary.opacity(0.7);
            // Custom button variants tint the idle fill, reducing contrast with on_fill.
            c.button_primary = p.fill;
            c.button_primary_foreground = p.on_fill;
            c.button_primary_hover = p.fill_hover;
            c.button_primary_active = p.fill_active;
            c.button = p.track;
            c.button_foreground = p.text;
            c.button_hover = p.selected;
            c.button_active = p.selected;
            c.button_secondary = p.track;
            c.button_secondary_foreground = p.text;
            c.button_secondary_hover = p.selected;
            c.button_secondary_active = p.selected;
            c.danger = p.danger_text;
            c.success = p.success_text;
            c.warning = p.warning_text;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Rgba) -> f32 {
        let part = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
    }

    fn contrast(text: Hsla, ground: Hsla) -> f32 {
        let (a, b) = (
            luminance(ground.blend(text).into()),
            luminance(ground.into()),
        );
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn unit_text_meets_aa_on_every_surface_in_both_modes() {
        for dark in [false, true] {
            let p = Palette::read(dark).unwrap();
            for ground in [
                p.canvas,
                p.sheet,
                p.panel,
                p.popover,
                p.canvas.blend(p.track),
                p.panel.blend(p.track),
                p.sheet.blend(p.hover),
            ] {
                for (name, tone) in [
                    ("text", p.text),
                    ("secondary", p.secondary),
                    ("accent", p.accent),
                    ("danger", p.danger_text),
                    ("warning", p.warning_text),
                    ("success", p.success_text),
                    ("governance", p.governance),
                ] {
                    let ratio = contrast(tone, ground);
                    assert!(ratio >= 4.5, "{name} {ratio:.2}, dark: {dark}");
                }
            }
            for ground in [p.fill, p.fill_hover, p.fill_active, p.selection] {
                assert!(contrast(p.on_fill, ground) >= 4.5, "dark: {dark}");
            }
        }
    }

    /// The desktop picture shows through the sidebar, so take the two extremes.
    /// macOS adds its own fill to Liquid Glass. These greys are what it shows
    /// over a black and a white desktop, measured on macOS 27.
    #[test]
    fn unit_sidebar_text_meets_aa_over_black_and_white_desktops() {
        let grey = |v: u8| Hsla::from(gpui_kit::rgb(u32::from(v) * 0x01_01_01));
        for (dark, glass) in [(false, [133, 240]), (true, [20, 114])] {
            let p = Palette::read(dark).unwrap();
            let grounds = [gpui_kit::black(), gpui_kit::white()]
                .map(|desktop| desktop.blend(p.sidebar))
                .into_iter()
                .chain(glass.map(|v| grey(v).blend(p.sidebar_glass)))
                .chain([p.sidebar_plain]);
            for ground in grounds {
                let chosen = ground.blend(p.selected);
                assert!(contrast(p.sidebar_muted, ground) >= 4.5, "dark: {dark}");
                assert!(contrast(p.text, chosen) >= 4.5, "dark: {dark}");
                // Icons, which only have to stand out.
                assert!(contrast(p.sidebar_icon, chosen) >= 3., "dark: {dark}");
            }
        }
    }

    #[test]
    fn unit_glass_opacity_starts_from_the_tokens_and_ignores_a_bad_file() {
        let (light, dark) = (Palette::read(false).unwrap(), Palette::read(true).unwrap());
        // One setting covers both modes, so they have to start level.
        assert_eq!(light.sidebar_glass.a, dark.sidebar_glass.a);
        assert_eq!(light.sidebar.a, dark.sidebar.a);
        assert_eq!(GlassOpacity::default().over(light.sidebar), light.sidebar);
        assert_eq!(GlassOpacity(Some(0)).over(light.sidebar).a, 0.);
        assert_eq!(GlassOpacity(Some(100)).over(dark.sidebar).a, 1.);
        assert_eq!(GlassOpacity::parse("40\n"), GlassOpacity(Some(40)));
        for bad in ["", "101", "-1", "clear"] {
            assert_eq!(GlassOpacity::parse(bad), GlassOpacity(None), "{bad}");
        }
    }
}
