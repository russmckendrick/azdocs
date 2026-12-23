//! Read only the literal colour tokens from the existing desktop design sheet.
//! A missing token fails at startup instead of silently creating a second palette.
use anyhow::{Context as _, Result};
use azdocs::labels::Labels;
use gpui_kit::{
    App, Global, Hsla, Rgba, Window,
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
    pub land: Hsla,
    pub coast: Hsla,
    pub south: Hsla,
    pub governance: Hsla,
    pub info: Hsla,
    pub sea: Hsla,
    pub canvas: Hsla,
    pub panel: Hsla,
    pub track: Hsla,
    pub text: Hsla,
    pub secondary: Hsla,
    pub border: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub accent: Hsla,
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub fill_active: Hsla,
    pub on_fill: Hsla,
    pub danger: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub navy: Hsla,
    pub ink: Hsla,
    pub ice: Hsla,
    pub muted: Hsla,
    pub lift: Hsla,
    pub pressed: Hsla,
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
            ".atlas-shell {",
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
            land: get("--map-land")?,
            coast: get("--map-coast")?,
            south: get("--map-land-south")?,
            governance: get("--az-governance")?,
            info: get("--az-info")?,
            sea: get("--map-sea")?,
            canvas: get("--az-canvas")?,
            panel: get("--az-surface-1")?,
            track: get("--az-surface-3")?,
            text: get("--az-text-primary")?,
            secondary: get("--az-text-secondary")?,
            border: get("--az-border")?,
            line: get("--az-border-subtle")?,
            hover: get("--az-hover")?,
            selected: get("--az-selected")?,
            accent: get("--az-primary")?,
            fill: get("--az-primary-fill")?,
            fill_hover: get("--az-primary-fill-hover")?,
            fill_active: get("--az-primary-fill-active")?,
            on_fill: get("--az-on-primary")?,
            danger: get("--az-danger")?,
            success: get("--az-success")?,
            warning: get("--az-warning")?,
            navy: get("--deep")?,
            ink: get("--ink")?,
            ice: get("--ice")?,
            muted: get("--muted")?,
            lift: get("--lift")?,
            pressed: get("--frame-selected")?,
        })
    }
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
            t.font_family = "Inter".into();
            t.font_size = px(16.);
            t.radius = px(7.);
            let c = &mut t.colors;
            c.background = p.panel;
            c.foreground = p.text;
            c.border = p.border;
            c.input = p.border;
            c.muted = p.track;
            c.muted_foreground = p.secondary;
            c.primary = p.fill;
            c.primary_foreground = p.on_fill;
            c.primary_hover = p.fill_hover;
            c.primary_active = p.fill_active;
            c.ring = p.accent;
            c.accent = p.selected;
            c.accent_foreground = p.text;
            c.popover = p.panel;
            c.popover_foreground = p.text;
            c.accordion = p.panel;
            c.list = p.panel;
            c.list_hover = p.hover;
            c.list_active = p.selected;
            c.list_active_border = p.selected;
            // Custom button variants tint the idle fill, reducing contrast with on_fill.
            c.button_primary = p.fill;
            c.button_primary_foreground = p.on_fill;
            c.button_primary_hover = p.fill_hover;
            c.button_primary_active = p.fill_active;
            c.button = p.panel;
            c.button_foreground = p.text;
            c.button_hover = p.hover;
            c.button_active = p.selected;
            c.danger = p.danger;
            c.success = p.success;
            c.warning = p.warning;
        });
    }
}
