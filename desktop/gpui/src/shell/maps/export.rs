//! Saves the open map as an SVG that stands on its own. The estate is written
//! whole, whatever part of it the window shows; the world as it is turned.
//!
//! The picture on screen is a tree of native elements, so it cannot be captured
//! as vectors. This draws the same plan with the same tokens.
use super::*;
use crate::theme::Palette;
use azdocs::diagram::{
    svg::escape,
    text::{ellipsize, text_width, wrap_to_width},
};
use base64::Engine as _;
use explore::focus::Lit;
use regions::{Callout, Pin, Projection};
use std::fmt::Write as _;

const FONT: &str =
    "-apple-system, BlinkMacSystemFont, 'Segoe UI', Inter, 'IBM Plex Sans', Arial, sans-serif";
const MARGIN: f32 = 32.;
/// The heading above the map and the key below it.
const HEADING: f32 = 46.;
const KEY: f32 = 34.;
const BODY: f64 = 13.;
const SMALL: f64 = 11.25;
/// How fast a dot travels, in pixels a second.
const PACE: f32 = 110.;

/// What the picture should say beyond the plan itself.
pub(super) struct Caption {
    pub title: String,
    pub detail: String,
}

fn hex(c: Hsla) -> String {
    format!("#{:06x}", u32::from(c.to_rgb()) >> 8)
}
fn paint(name: &str, c: Hsla) -> String {
    if c.a >= 0.995 {
        format!(r#"{name}="{}""#, hex(c))
    } else {
        format!(r#"{name}="{}" {name}-opacity="{:.3}""#, hex(c), c.a)
    }
}
fn uri(icon: &Image) -> String {
    format!(
        "data:image/svg+xml;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&icon.bytes)
    )
}

struct Sheet {
    out: String,
    p: Palette,
}

impl Sheet {
    fn new(width: f32, height: f32, ground: Hsla, caption: &Caption, p: Palette) -> Self {
        let mut out = String::new();
        let _ = write!(
            out,
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:.0} {h:.0}" "#,
                r#"width="{w:.0}" height="{h:.0}" font-family="{font}" role="img">"#,
                "\n<title>{title}</title>\n",
                // A viewer that asked for less motion gets the still picture.
                "<style>@media (prefers-reduced-motion: reduce) {{ .moving {{ display: none }} }}</style>\n",
                r#"<rect width="{w:.0}" height="{h:.0}" {fill}/>"#,
                "\n",
            ),
            w = width,
            h = height,
            font = FONT,
            title = escape(&caption.title),
            fill = paint("fill", ground),
        );
        Self { out, p }
    }

    fn text(&mut self, x: f32, y: f32, size: f64, strong: bool, color: Hsla, value: &str) {
        self.anchored(x, y, size, strong, color, "start", value)
    }

    #[allow(clippy::too_many_arguments)]
    fn anchored(
        &mut self,
        x: f32,
        y: f32,
        size: f64,
        strong: bool,
        color: Hsla,
        anchor: &str,
        value: &str,
    ) {
        let _ = writeln!(
            self.out,
            r#"<text x="{x:.1}" y="{y:.1}" font-size="{size}"{weight}{at} {fill}>{value}</text>"#,
            weight = if strong { r#" font-weight="600""# } else { "" },
            at = if anchor == "start" {
                String::new()
            } else {
                format!(r#" text-anchor="{anchor}""#)
            },
            fill = paint("fill", color),
            value = escape(value),
        );
    }

    fn rect(&mut self, t: Tile, radius: f32, fill: Hsla, edge: Option<(Hsla, f32)>) {
        let _ = writeln!(
            self.out,
            r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{radius}" {}{}/>"#,
            t.x,
            t.y,
            t.w,
            t.h,
            paint("fill", fill),
            edge.map_or_else(String::new, |(c, w)| format!(
                r#" {} stroke-width="{w}""#,
                paint("stroke", c)
            )),
        );
    }

    fn heading(&mut self, caption: &Caption) {
        self.text(MARGIN, 30., 15., true, self.p.text, &caption.title);
        self.text(MARGIN, 48., SMALL, false, self.p.secondary, &caption.detail);
    }

    fn finish(mut self) -> String {
        self.out.push_str("</svg>\n");
        self.out
    }
}

/// The run of a connector with the same rounded turns as on screen.
fn trail(points: &[Coord]) -> String {
    let mut d = format!("M{:.1} {:.1}", points[0].x, points[0].y);
    for corner in points.windows(3) {
        let [a, p, b] = [corner[0], corner[1], corner[2]];
        let before = (a.x - p.x).abs() + (a.y - p.y).abs();
        let after = (b.x - p.x).abs() + (b.y - p.y).abs();
        let r = 8f32.min(before / 2.).min(after / 2.);
        if r > 0. {
            let toward =
                |q: Coord, len: f32| (p.x + (q.x - p.x) * r / len, p.y + (q.y - p.y) * r / len);
            let (ax, ay) = toward(a, before);
            let (bx, by) = toward(b, after);
            let _ = write!(d, "L{ax:.1} {ay:.1}Q{:.1} {:.1} {bx:.1} {by:.1}", p.x, p.y);
        }
    }
    let end = points[points.len() - 1];
    let _ = write!(d, "L{:.1} {:.1}", end.x, end.y);
    d
}

fn length(points: &[Coord]) -> f32 {
    points
        .windows(2)
        .map(|s| (s[1].x - s[0].x).abs() + (s[1].y - s[0].y).abs())
        .sum()
}

pub(super) fn estate(
    scene: &Scene,
    lit: Option<&Lit>,
    class: Option<&str>,
    animated: bool,
    caption: &Caption,
    p: Palette,
    w: &Labels,
) -> String {
    let g = &scene.graph;
    let tiles = || {
        scene
            .layout
            .nodes
            .iter()
            .flatten()
            .copied()
            .chain(scene.frames.iter().map(|f| f.bounds))
    };
    let points = || scene.layout.lines.iter().flatten();
    // Badges stand a little above their icon.
    let left = tiles()
        .map(|t| t.x)
        .chain(points().map(|c| c.x))
        .fold(f32::INFINITY, f32::min);
    let top = tiles()
        .map(|t| t.y - 10.)
        .chain(points().map(|c| c.y))
        .fold(f32::INFINITY, f32::min);
    let right = tiles()
        .map(|t| t.x + t.w)
        .chain(points().map(|c| c.x))
        .fold(f32::NEG_INFINITY, f32::max);
    let bottom = tiles()
        .map(|t| t.y + t.h)
        .chain(points().map(|c| c.y))
        .fold(f32::NEG_INFINITY, f32::max);
    let (left, top, right, bottom) = if left.is_finite() {
        (left, top, right, bottom)
    } else {
        (0., 0., 0., 0.)
    };
    let families: Vec<_> = g
        .kind_classes
        .iter()
        .map(|k| {
            let name = format!("{} {}", w.desktop.topology.kind_classes[&k.class], k.count);
            let room = text_width(&name, SMALL) as f32 + 38.;
            (k, name, room)
        })
        .collect();
    let key: f32 = families.iter().map(|(_, _, room)| room).sum();
    let title = text_width(&caption.title, 15.).max(text_width(&caption.detail, SMALL)) as f32;
    let width = (right - left).max(key).max(title) + MARGIN * 2.;
    let height = bottom - top + MARGIN * 2. + HEADING + if key > 0. { KEY } else { 0. };

    let mut s = Sheet::new(width, height, p.graph_canvas, caption, p);
    // Each picture is held once, however many resources share it.
    let mut icons: Vec<&Arc<Image>> = vec![];
    let slots: Vec<Option<usize>> = scene
        .icons
        .iter()
        .map(|icon| {
            let icon = icon.as_ref()?;
            Some(
                icons
                    .iter()
                    .position(|held| held.id == icon.id)
                    .unwrap_or_else(|| {
                        icons.push(icon);
                        icons.len() - 1
                    }),
            )
        })
        .collect();
    s.out.push_str("<defs>\n");
    for (i, icon) in icons.iter().enumerate() {
        let _ = writeln!(
            s.out,
            r#"<symbol id="icon-{i}" viewBox="0 0 48 48"><image width="48" height="48" href="{}"/></symbol>"#,
            uri(icon)
        );
    }
    let _ = writeln!(
        s.out,
        r#"<pattern id="grid" width="24" height="24" patternUnits="userSpaceOnUse"><rect width="1.5" height="1.5" {}/></pattern>"#,
        paint("fill", p.grid)
    );
    s.out.push_str("</defs>\n");
    let _ = writeln!(
        s.out,
        r#"<rect width="{width:.0}" height="{height:.0}" fill="url(#grid)"/>"#
    );
    s.heading(caption);
    let _ = writeln!(
        s.out,
        r#"<g transform="translate({:.1} {:.1})">"#,
        (width - (right - left)) / 2. - left,
        MARGIN + HEADING - top
    );

    let bright = |i: usize| lit.is_none_or(|l| l.nodes[i]);
    let faint = format!(r#" opacity="{}""#, explore::focus::DIM);
    let shade = |on: bool| if on { "" } else { faint.as_str() };
    let icon = |slot: Option<usize>, x: f32, y: f32, size: f32| {
        slot.map_or_else(String::new, |i| {
            format!(
                r##"<use href="#icon-{i}" x="{x:.1}" y="{y:.1}" width="{size}" height="{size}"/>"##
            ) + "\n"
        })
    };

    for frame in &scene.frames {
        let b = frame.bounds;
        s.rect(b, 16., p.panel, Some((p.border, 1.)));
        let lane = &g.lanes[frame.lane];
        let room = b.w - 32. - text_width(&frame.summary, SMALL) as f32;
        s.text(
            b.x + 16.,
            b.y + 34.,
            BODY,
            true,
            p.text,
            &ellipsize(&lane.name, BODY, f64::from(room - 16.)),
        );
        s.anchored(
            b.x + b.w - 16.,
            b.y + 34.,
            SMALL,
            false,
            p.secondary,
            "end",
            &frame.summary,
        );
    }
    for &i in scene.children.keys() {
        let Some(t) = scene.layout.nodes[i] else {
            continue;
        };
        let n = &g.nodes[i];
        let _ = writeln!(s.out, "<g{}>", shade(bright(i)));
        s.rect(t, 12., p.graph_canvas, Some((p.node_border, 1.)));
        let detail = icon(slots[i], t.x + 12., t.y + 11., 20.);
        s.out.push_str(&detail);
        let room = t.w - 56. - text_width(&n.subtitle, SMALL) as f32;
        s.text(
            t.x + 40.,
            t.y + 26.,
            BODY,
            true,
            p.text,
            &ellipsize(&n.name, BODY, f64::from(room - 12.)),
        );
        s.anchored(
            t.x + t.w - 14.,
            t.y + 26.,
            SMALL,
            false,
            p.secondary,
            "end",
            &n.subtitle,
        );
        s.out.push_str("</g>\n");
    }
    let networks = || {
        g.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| matches!(n.kind.as_str(), "vnet" | "subnet"))
            .filter_map(|(i, n)| Some((i, n, scene.layout.nodes[i]?)))
    };
    for (i, n, t) in networks() {
        let color = p.kinds[usize::from(n.kind == "vnet")];
        let _ = writeln!(s.out, "<g{}>", shade(bright(i)));
        s.rect(
            t,
            14.,
            color.opacity(0.065),
            Some((color.opacity(0.55), 1.)),
        );
        if n.kind == "vnet" && !g.nodes.iter().any(|m| m.parent_id.as_ref() == Some(&n.id)) {
            let art = icon(
                slots[i],
                t.x + (t.w - 44.) / 2.,
                t.y + (t.h - 44.) / 2.,
                44.,
            );
            s.out.push_str(&art);
        }
        s.out.push_str("</g>\n");
    }

    for (i, (path, link)) in scene.layout.lines.iter().zip(&g.links).enumerate() {
        if path.len() < 2 {
            continue;
        }
        let shown = lit.is_none_or(|l| l.links[i]) && class.is_none_or(|k| k == link.kind_class);
        let color = explore::kind_color(p, &link.kind_class);
        let d = trail(path);
        let end = path[path.len() - 1];
        let tail = path[path.len() - 2];
        let run = (end.x - tail.x).abs() + (end.y - tail.y).abs();
        let (ux, uy) = if run > 0. {
            ((end.x - tail.x) / run, (end.y - tail.y) / run)
        } else {
            (1., 0.)
        };
        let _ = writeln!(
            s.out,
            concat!(
                r#"<g{shade} fill="{c}"><title>{label}</title><path d="{d}" fill="none" stroke="{c}" stroke-width="1.5"/>"#,
                r#"<circle cx="{sx:.1}" cy="{sy:.1}" r="2.5"/>"#,
                r#"<path d="M{ex:.1} {ey:.1}L{ax:.1} {ay:.1}L{bx:.1} {by:.1}Z"/>"#,
            ),
            shade = shade(shown),
            d = d,
            c = hex(color),
            label = escape(&link.label),
            sx = path[0].x,
            sy = path[0].y,
            ex = end.x,
            ey = end.y,
            ax = end.x - ux * 7. - uy * 3.9,
            ay = end.y - uy * 7. + ux * 3.9,
            bx = end.x - ux * 7. + uy * 3.9,
            by = end.y - uy * 7. - ux * 3.9,
        );
        if animated && shown {
            let time = (length(path) / PACE).clamp(1.2, 9.);
            // Started apart, so the dots do not march in step.
            let begun = (i as f32 * 0.618).fract() * time;
            let _ = writeln!(
                s.out,
                concat!(
                    r#"<circle class="moving" r="3.5" visibility="hidden" stroke="{halo}" stroke-width="1.5">"#,
                    // A viewer without motion would leave it in the corner.
                    r#"<set attributeName="visibility" to="visible"/>"#,
                    r#"<animateMotion dur="{time:.2}s" begin="-{begun:.2}s" repeatCount="indefinite" path="{d}"/></circle>"#,
                ),
                halo = hex(p.node),
                time = time,
                begun = begun,
                d = d,
            );
        }
        s.out.push_str("</g>\n");
    }

    for (i, n) in g.nodes.iter().enumerate() {
        if scene.children.contains_key(&i) || matches!(n.kind.as_str(), "vnet" | "subnet") {
            continue;
        }
        let Some(t) = scene.layout.nodes[i] else {
            continue;
        };
        let _ = writeln!(s.out, "<g{}>", shade(bright(i)));
        if matches!(n.kind.as_str(), "resource" | "external") {
            let mid = t.x + t.w / 2.;
            let border = if n.kind == "external" {
                p.kinds[1]
            } else {
                p.node_border
            };
            let plate = Tile {
                x: mid - 34.,
                y: t.y + 2.,
                w: 68.,
                h: 68.,
                entry: false,
            };
            s.rect(plate, 15., p.node, Some((border, 1.)));
            let art = icon(slots[i], mid - 21., t.y + 15., 42.);
            s.out.push_str(&art);
            let mut y = t.y + 85.;
            for line in wrap_to_width(&n.name, SMALL, f64::from(t.w - 8.), 2) {
                s.anchored(mid, y, SMALL, true, p.text, "middle", &line);
                y += 14.;
            }
            let detail = ellipsize(&n.subtitle, SMALL, f64::from(t.w));
            s.anchored(mid, y, SMALL, false, p.secondary, "middle", &detail);
            if n.finding_count > 0 {
                let count = n.finding_count.to_string();
                let w = text_width(&count, SMALL) as f32 + 26.;
                let badge = Tile {
                    x: mid - 54.,
                    y: t.y - 6.,
                    w,
                    h: 18.,
                    entry: false,
                };
                s.rect(badge, 9., p.node, Some((p.warning_text.opacity(0.5), 1.)));
                let _ = writeln!(
                    s.out,
                    r#"<path d="M{:.1} {:.1}l5 9h-10z" fill="none" stroke="{}" stroke-width="1.2" stroke-linejoin="round"/>"#,
                    badge.x + 11.,
                    badge.y + 4.,
                    hex(p.warning_text)
                );
                s.text(
                    badge.x + 19.,
                    badge.y + 13.,
                    SMALL,
                    true,
                    p.warning_text,
                    &count,
                );
            }
        } else {
            s.rect(t, 10., p.node, Some((p.node_border, 1.)));
            let room = f64::from(t.w - 27. - 8. - 28.);
            let name = ellipsize(&n.name, SMALL, room);
            let detail = ellipsize(&n.subtitle, SMALL, room);
            let words = text_width(&name, SMALL).max(text_width(&detail, SMALL)) as f32;
            let x = t.x + (t.w - words - 35.) / 2.;
            let art = icon(slots[i], x, t.y + (t.h - 27.) / 2., 27.);
            s.out.push_str(&art);
            let mid = t.y + t.h / 2.;
            s.text(x + 35., mid - 3., SMALL, true, p.text, &name);
            s.text(x + 35., mid + 12., SMALL, false, p.secondary, &detail);
        }
        s.out.push_str("</g>\n");
    }
    // Last, as on screen: a line may pass a frame's name but never cover it.
    for (i, n, t) in networks() {
        let color = p.kinds[usize::from(n.kind == "vnet")];
        let name = ellipsize(&n.name, SMALL, f64::from(t.w - 34.));
        let room = t.w - 34. - text_width(&name, SMALL) as f32;
        let detail = if text_width(&n.subtitle, SMALL) < f64::from(room - 8.) {
            n.subtitle.as_str()
        } else {
            ""
        };
        let named = text_width(&name, SMALL) as f32 * 1.06;
        let extra = if detail.is_empty() {
            0.
        } else {
            text_width(detail, SMALL) as f32 + 8.
        };
        let _ = writeln!(s.out, "<g{}>", shade(bright(i)));
        let pill = Tile {
            x: t.x + 10.,
            y: t.y - 12.,
            w: named + extra + 18.,
            h: 24.,
            entry: false,
        };
        s.rect(pill, 12., p.graph_canvas, None);
        s.text(pill.x + 9., pill.y + 16., SMALL, true, color, &name);
        s.text(
            pill.x + 17. + named,
            pill.y + 16.,
            SMALL,
            false,
            p.secondary,
            detail,
        );
        s.out.push_str("</g>\n");
    }
    s.out.push_str("</g>\n");

    let mut x = MARGIN;
    let y = height - 24.;
    for (family, name, room) in families {
        let bar = Tile {
            x,
            y: y - 5.,
            w: 12.,
            h: 3.,
            entry: false,
        };
        s.rect(bar, 1.5, explore::kind_color(p, &family.class), None);
        s.text(x + 18., y, SMALL, false, p.secondary, &name);
        x += room;
    }
    s.finish()
}

pub(super) struct World<'a> {
    pub proj: Projection,
    pub view: (f32, f32),
    pub radius: f32,
    pub land: &'a [Vec<f32>],
    pub pins: Vec<Pin>,
}

pub(super) fn world(map: World<'_>, animated: bool, caption: &Caption, p: Palette) -> String {
    let (width, height) = map.view;
    let globe = map.proj.globe;
    let mut s = Sheet::new(
        width,
        height + HEADING,
        if globe { p.canvas } else { p.sea },
        caption,
        p,
    );
    let ink = p.kinds[1];
    let _ = writeln!(
        s.out,
        concat!(
            "<defs>{sky}{rim}",
            r#"<clipPath id="stage"><rect width="{w:.0}" height="{h:.0}"/></clipPath>"#,
            r#"<linearGradient id="land" x1="0" y1="0" x2=".6" y2="1"><stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>"#,
            r#"<pattern id="hatch" width="6.6" height="6.6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="1.4" height="6.6" {hatch}/></pattern>"#,
            r#"<pattern id="dots" width="22" height="22" patternUnits="userSpaceOnUse"><rect width="1.5" height="1.5" {dots}/></pattern></defs>"#,
        ),
        sky = regions::atmosphere_gradient(p, false, "sky"),
        rim = regions::atmosphere_gradient(p, true, "rim"),
        w = width,
        h = height,
        a = hex(p.land.blend(ink.opacity(0.32))),
        b = hex(p.south),
        hatch = paint("fill", ink.opacity(0.31)),
        dots = paint("fill", p.coast.opacity(0.38)),
    );
    let _ = writeln!(
        s.out,
        r#"<rect width="{width:.0}" height="{:.0}" fill="url(#dots)"/>"#,
        height + HEADING
    );
    let _ = writeln!(
        s.out,
        r#"<g transform="translate(0 {HEADING})" clip-path="url(#stage)">"#
    );
    let (cx, cy) = (f32::from(map.proj.centre.x), f32::from(map.proj.centre.y));
    if globe {
        let _ = writeln!(
            s.out,
            r#"<circle cx="{cx:.1}" cy="{cy:.1}" r="{:.1}" fill="url(#sky)" stroke="{}"/>"#,
            map.radius,
            hex(p.coast)
        );
    }
    let line = |points: &[Point<Pixels>]| {
        let mut d = String::new();
        for (i, at) in points.iter().enumerate() {
            let _ = write!(
                d,
                "{}{:.1} {:.1}",
                if i == 0 { "M" } else { "L" },
                f32::from(at.x),
                f32::from(at.y)
            );
        }
        d
    };
    let mut coast = String::new();
    for ring in map.land {
        let points = map.proj.polygon(ring);
        if points.len() >= 3 {
            coast.push_str(&line(&points));
            coast.push('Z');
        }
    }
    let _ = writeln!(
        s.out,
        concat!(
            r#"<path id="coast" d="{coast}" fill="url(#land)" stroke="{edge}" stroke-width="0.8"/>"#,
            r#"<path d="{coast}" fill="url(#hatch)"/>"#,
        ),
        coast = coast,
        edge = hex(p.coast.blend(ink.opacity(0.65))),
    );
    let grid: String = map.proj.graticule().iter().map(|run| line(run)).collect();
    let _ = writeln!(
        s.out,
        r#"<path d="{grid}" fill="none" stroke-width="0.65" {}/>"#,
        paint("stroke", p.coast.opacity(0.38))
    );
    if globe {
        let _ = writeln!(
            s.out,
            r#"<circle cx="{cx:.1}" cy="{cy:.1}" r="{:.1}" fill="url(#rim)"/>"#,
            map.radius
        );
    }
    for (i, pin) in map.pins.iter().enumerate() {
        let (x, y) = (f32::from(pin.at.x), f32::from(pin.at.y));
        let used = pin.total > 0;
        let color = if used { p.governance } else { p.secondary };
        if pin.hot {
            let _ = writeln!(
                s.out,
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="10" {}/>"#,
                paint("fill", color.opacity(0.3))
            );
        }
        if animated && used {
            let begun = (i as f32 * 0.618).fract() * 2.8;
            let _ = writeln!(
                s.out,
                concat!(
                    r#"<circle class="moving" cx="{x:.1}" cy="{y:.1}" r="5" fill="none" stroke="{c}" stroke-width="1.5">"#,
                    r#"<animate attributeName="r" values="5;22" dur="2.8s" begin="-{begun:.2}s" repeatCount="indefinite"/>"#,
                    r#"<animate attributeName="stroke-opacity" values=".8;0" dur="2.8s" begin="-{begun:.2}s" repeatCount="indefinite"/></circle>"#,
                ),
                x = x,
                y = y,
                c = hex(color),
                begun = begun,
            );
        }
        let radius = match (pin.hot, used) {
            (true, _) => 5.5,
            (_, true) => 4.5,
            _ => 3.,
        };
        let _ = writeln!(
            s.out,
            r#"<circle cx="{x:.1}" cy="{y:.1}" r="{radius}" {} stroke="{}"><title>{}</title></circle>"#,
            paint("fill", if used { color } else { p.canvas }),
            hex(if used { p.panel } else { p.secondary }),
            escape(&pin.region.display_name),
        );
    }
    for Callout {
        region,
        total,
        pin,
        active,
        rect,
        to,
    } in regions::callouts(map.pins, map.view)
    {
        let color = if active { p.governance } else { p.secondary };
        let _ = writeln!(
            s.out,
            r#"<path d="M{:.1} {:.1}L{:.1} {:.1}" stroke="{}"/>"#,
            f32::from(pin.x),
            f32::from(pin.y),
            f32::from(to.x),
            f32::from(to.y),
            hex(color)
        );
        let plate = Tile {
            x: rect.left().into(),
            y: rect.top().into(),
            w: rect.size.width.into(),
            h: 30.,
            entry: false,
        };
        let edge = if active { color } else { p.border };
        s.rect(plate, 15., p.popover, Some((edge, 1.)));
        s.text(
            plate.x + 11.,
            plate.y + 19.,
            SMALL,
            true,
            p.text,
            &region.display_name,
        );
        if total > 0 {
            let count = total.to_string();
            let w = text_width(&count, SMALL) as f32 + 16.;
            let pill = Tile {
                x: plate.x + plate.w - w - 6.,
                y: plate.y + 6.,
                w,
                h: 18.,
                entry: false,
            };
            let (fill, ink) = if active {
                (p.governance, p.popover)
            } else {
                (p.track, p.text)
            };
            s.rect(pill, 9., fill, None);
            s.anchored(
                pill.x + w / 2.,
                pill.y + 13.,
                SMALL,
                true,
                ink,
                "middle",
                &count,
            );
        }
    }
    s.out.push_str("</g>\n");
    s.heading(caption);
    s.finish()
}

impl Maps {
    fn caption(&self, cx: &App) -> Caption {
        let w = words(cx);
        let snap = self.estate.snapshot();
        let mut title = snap.name.clone();
        if self.route == Route::Regions {
            title = format!("{title} · {}", Route::Regions.title(cx));
        } else if let TopologyMode::Neighbourhood { resource_id, .. } = &self.request.mode {
            title = azdocs::labels::fill(
                &w.desktop.topology.neighbourhood_stage,
                &[(
                    "name",
                    &self.estate.row_index(resource_id).map_or_else(
                        || azdocs::model::short_name(resource_id).to_owned(),
                        |ix| self.estate.rows[ix].resource.name.clone(),
                    ),
                )],
            );
        } else if let [sub] = self.request.scope.subscriptions.as_slice()
            && let Some(sub) = self.estate.subscriptions.iter().find(|s| &s.id == sub)
        {
            title = format!("{title} · {}", sub.name);
        }
        Caption {
            title,
            detail: snap.date.clone(),
        }
    }

    /// The map in front, as it is filtered, focused and turned.
    pub(super) fn picture(&self, animated: bool, cx: &App) -> Option<String> {
        let p = palette(cx);
        let caption = self.caption(cx);
        if self.route == Route::Regions {
            let proj = self.projection(true);
            return Some(world(
                World {
                    proj,
                    view: self.view,
                    radius: self.radius(),
                    land: &self.land,
                    pins: self.pins(proj, true),
                },
                animated,
                &caption,
                p,
            ));
        }
        Some(estate(
            self.scene.as_ref()?,
            self.lit().as_ref(),
            self.browser.class.as_deref(),
            animated,
            &caption,
            p,
            words(cx),
        ))
    }

    pub(super) fn save_picture(&self, animated: bool, cx: &mut Context<Self>) {
        let Some(svg) = self.picture(animated, cx) else {
            return;
        };
        let name: String = self
            .caption(cx)
            .title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "-_ ".contains(c) {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let name = azdocs::labels::fill(&words(cx).gpui.map_file, &[("name", &name)]);
        // Started from the Finder, the current folder is the whole disk.
        let folder = std::env::home_dir()
            .map(|home| home.join("Downloads"))
            .filter(|path| path.is_dir())
            .unwrap_or_else(|| ".".into());
        let ask = cx.prompt_for_new_path(&folder, Some(&name));
        let owner = self.owner.clone();
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = ask.await else {
                return;
            };
            let shown = path.display().to_string();
            let result = cx
                .background_spawn(async move { std::fs::write(path, svg) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                let g = &words(cx).gpui;
                match result {
                    Ok(()) => s.tell(azdocs::labels::fill(&g.map_saved, &[("path", &shown)]), cx),
                    Err(error) => s.fail(
                        azdocs::labels::fill(&g.map_not_saved, &[("error", &error)]),
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    /// The button that saves this map, still or moving.
    pub(super) fn save_menu(&self, anchor: Anchor, cx: &Context<Self>) -> impl IntoElement {
        let g = &words(cx).gpui;
        let item = |label: &String, value| MenuEntry::Item {
            label: label.clone(),
            value,
            selected: false,
        };
        grouped_picker_at(
            anchor,
            Button::new("save-map")
                .ghost()
                .small()
                .icon(Icon::new(IconName::Download))
                .accessibility_label(g.save_map.clone())
                .tooltip(g.save_map.clone()),
            vec![
                item(&g.save_map_static, false),
                item(&g.save_map_animated, true),
            ],
            cx.processor(|s, animated, _, cx| s.save_picture(animated, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Caption, Estate, Instant, Labels, Palette, Route, Source, TopologyMode, TopologyRequest,
        escape, explore, layout_open,
    };
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[gpui_kit::test]
    fn unit_picture_is_valid_and_moves_only_when_asked(cx: &mut TestAppContext) {
        let (window, shell) = crate::shell::tests::open_map(cx, 1380.);
        for route in [Route::Explore, Route::Regions] {
            cx.update_window(window, |_, win, cx| {
                crate::shell::tests::go(&shell, route, win, cx);
                win.render_frame(cx);
                assert!(win.find("save-map").visible());
                let m = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
                let still = m.picture(false, cx).unwrap();
                let moving = m.picture(true, cx).unwrap();
                assert!(!still.contains("<animate"));
                assert!(moving.contains("<animate"));
                for svg in [&still, &moving] {
                    azdocs::diagram::png::from_svg(svg, 1.).unwrap();
                }
                if route == Route::Explore {
                    for n in &m.scene.as_ref().unwrap().graph.nodes {
                        assert!(still.contains(&*escape(&n.name)), "{}", n.name);
                    }
                }
            })
            .unwrap();
        }
    }

    #[gpui_kit::test]
    fn unit_menu_writes_the_chosen_kind_of_picture(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        for (steps, moves) in [(1, false), (2, true)] {
            let (window, shell) = crate::shell::tests::open_map(cx, 1380.);
            cx.update_window(window, |_, win, cx| {
                win.render_frame(cx);
                win.click("save-map", cx);
                win.render_frame(cx);
                for _ in 0..steps {
                    win.press("down", cx);
                }
                win.press("enter", cx);
            })
            .unwrap();
            cx.run_until_parked();
            let path = folder.path().join(format!("{moves}.svg"));
            cx.simulate_new_path_selection(|_| Some(path.clone()));
            cx.run_until_parked();
            let svg = std::fs::read_to_string(&path).unwrap();
            assert_eq!(svg.contains("<animate"), moves);
            cx.update(|cx| {
                let notice = shell.read(cx).notice.clone().unwrap();
                assert!(notice.contains(&path.display().to_string()));
            });
        }
    }

    #[gpui_kit::test]
    #[ignore = "writes pictures to look at"]
    fn preview_world(cx: &mut TestAppContext) {
        let (window, shell) = crate::shell::tests::open_map(cx, 1380.);
        let out =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../output/preview/maps");
        std::fs::create_dir_all(&out).unwrap();
        for globe in [true, false] {
            cx.update_window(window, |_, win, cx| {
                crate::shell::tests::go(&shell, Route::Regions, win, cx);
                let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
                maps.update(cx, |m, cx| {
                    m.globe = globe;
                    m.recenter(true, cx);
                });
                win.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let maps = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
                let svg = maps.picture(true, cx).unwrap();
                let file = out.join(if globe { "globe" } else { "flat map" });
                let png = azdocs::diagram::png::from_svg(&svg, 1.).unwrap();
                std::fs::write(file.with_extension("png"), png).unwrap();
                std::fs::write(file.with_extension("svg"), svg).unwrap();
            })
            .unwrap();
        }
    }

    /// Draws the maps of a real database to `output/preview/maps`, to look at:
    /// `AZDOCS_DB=… cargo test -p azdocs-gpui -- --ignored preview_maps --nocapture`.
    #[test]
    #[ignore = "writes pictures to look at"]
    fn preview_maps() {
        let labels = Labels::builtin().unwrap();
        let estate = Estate::load(
            Source {
                path: std::env::var_os("AZDOCS_DB").map(Into::into),
                snapshot: None,
            },
            &labels,
        )
        .unwrap();
        let out =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../output/preview/maps");
        std::fs::create_dir_all(&out).unwrap();
        let all: Vec<_> = estate.subscriptions.iter().map(|s| s.id.clone()).collect();
        let mut jobs = vec![("estate".to_owned(), all.clone(), vec![], None)];
        let mut open = vec![];
        for sub in &estate.subscriptions {
            let mut groups = sub.groups.clone();
            groups.sort_by_key(|&g| std::cmp::Reverse(estate.groups[g].members.len()));
            groups.truncate(3);
            jobs.push((sub.name.clone(), vec![sub.id.clone()], groups.clone(), None));
            open.extend(groups);
        }
        jobs.push(("everything".to_owned(), all, open, None));
        let mut busy: Vec<_> = (0..estate.rows.len()).collect();
        busy.sort_by_key(|&i| std::cmp::Reverse(estate.rows[i].links.len()));
        for &i in busy.iter().take(2) {
            jobs.push((
                format!("near {}", estate.rows[i].resource.name),
                vec![],
                vec![],
                Some(i),
            ));
        }
        for (name, subs, open, near) in jobs {
            let request = TopologyRequest {
                mode: near.map_or_else(
                    || TopologyMode::Estate {
                        expanded_subscriptions: subs.clone(),
                    },
                    |i| TopologyMode::Neighbourhood {
                        resource_id: estate.rows[i].resource.id.clone(),
                        depth: 2,
                        kind_classes: vec![],
                    },
                ),
                scope: Default::default(),
                snapshot_id: None,
            };
            let begun = Instant::now();
            let open = open.into_iter().collect();
            let scene = layout_open(&estate, request, &labels, 1168., 720., &open).unwrap();
            let time = begun.elapsed();
            let (through, shared) = explore::route::tests::faults(&scene);
            println!(
                "{name}: {} links, {through} through a box, {shared} shared steps, {time:?}",
                scene.graph.links.len(),
            );
            for dark in [false, true] {
                let caption = Caption {
                    title: name.clone(),
                    detail: String::new(),
                };
                let p = Palette::read(dark).unwrap();
                let svg = super::estate(&scene, None, None, true, &caption, p, &labels);
                let file = out.join(format!("{name}{}", if dark { " dark" } else { "" }));
                if !dark {
                    let png = azdocs::diagram::png::from_svg(&svg, 1.).unwrap();
                    std::fs::write(file.with_extension("png"), png).unwrap();
                }
                std::fs::write(file.with_extension("svg"), svg).unwrap();
            }
        }
    }
}
