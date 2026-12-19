use super::*;
use std::fmt::Write as _;

#[derive(Clone, Copy)]
pub(super) struct Deck {
    pub x: f32,
    pub y: f32,
    pub width: i32,
    tone: &'static str,
}
impl Deck {
    pub fn lots(self, n: usize) -> impl Iterator<Item = (i32, i32, i32)> {
        let lots = &[
            (0, -33, 49),
            (-33, -16, 44),
            (33, -16, 48),
            (-66, 1, 39),
            (0, 1, 39),
            (66, 1, 36),
            (-33, 18, 34),
            (33, 18, 32),
            (-99, 18, 33),
            (99, 18, 34),
        ];
        let small = &[(0, -12, 47), (-34, 5, 33), (34, 5, 33)];
        let pair = &[(-32, 0, 43), (32, 0, 35)];
        let slots: &[(i32, i32, i32)] = match n {
            1 => &[(0, 0, 44)],
            2 => pair,
            3 => small,
            _ => lots,
        };
        slots
            .iter()
            .take(n)
            .map(move |&(x, y, h)| (x, if n > 3 { y + 10 } else { y }, h))
    }
    pub fn scale(self, n: usize) -> f32 {
        if n <= 3 {
            (self.width as f32 / 116.).min(1.45)
        } else {
            self.width as f32 / 194.
        }
    }
    pub fn extent(self) -> f32 {
        (self.width + 4) as f32 * 2.
    }
}

pub(super) fn decks(n: usize) -> Vec<Deck> {
    let deck = |x, y, width, tone| Deck { x, y, width, tone };
    match n {
        0 => vec![],
        1 => vec![deck(380., 235., 224, "mint")],
        2 => vec![deck(182., 200., 156, "sky"), deck(555., 248., 183, "mint")],
        _ => vec![
            deck(149., 132., 127, "sky"),
            deck(607., 132., 120, "violet"),
            deck(379., 339., 180, "mint"),
        ],
    }
}

fn color(c: Hsla) -> String {
    format!("#{:06x}", u32::from(c.to_rgb()) >> 8)
}

// Cache the architectural drawing separately from the full-colour Azure art.
// No snapshot text is interpolated into the SVG.
pub(super) fn texture(
    deck: Deck,
    n: usize,
    p: crate::theme::Palette,
) -> anyhow::Result<Arc<Image>> {
    let Deck { width, tone, .. } = deck;
    let x = width + 4;
    let h = width as f32 / 2.;
    let extent = deck.extent();
    let [glow, top, left, right] = colors(tone);
    let (shadow, paper) = (color(p.navy), color(p.ink));
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {extent} 312" width="{}" height="936" stroke-linejoin="round">
<defs>
<linearGradient id="face" x2="0" y2="1"><stop stop-color="{top}"/><stop offset="1" stop-color="{left}"/></linearGradient>
<linearGradient id="side" x2=".4" y2="1"><stop stop-color="{left}"/><stop offset="1" stop-color="{right}"/></linearGradient>
<linearGradient id="roof" x2="1" y2=".3"><stop stop-color="{glow}"/><stop offset="1" stop-color="{top}"/></linearGradient>
<radialGradient id="deck"><stop stop-color="{top}"/><stop offset="1" stop-color="{right}"/></radialGradient>
</defs>
<g transform="translate({x} 154)">
<path d="M-{width} 22L0 {}L{width} 22L0 {}Z" fill="{shadow}" opacity=".26"/>
<path d="M-{width} 0L0 {h}L{width} 0v16L0 {}L-{width} 16Z" fill="url(#side)" stroke="{top}"/>
<path d="M-{width} 10L0 {}L{width} 10" fill="none" stroke="{glow}" stroke-width="1.3"/>
<path d="M-{width} 0L0 {h}L{width} 0v5L0 {}L-{width} 5Z" fill="{top}" opacity=".6"/>
<path d="M-{width} 0L0 -{h}L{width} 0L0 {h}Z" fill="url(#deck)" stroke="{glow}" stroke-width="1.6"/>
<path d="M-{width} 0L0 -{h}L{width} 0L0 {h}Z" transform="scale(.945)" fill="{right}" fill-opacity=".28" stroke="{top}"/>"##,
        extent * 3.,
        h + 22.,
        22. - h,
        h + 16.,
        h + 10.,
        h + 5.
    );
    for i in 1..8 {
        let dx = width as f32 * i as f32 / 8.;
        let dy = dx / 2.;
        for sign in [-1., 1.] {
            write!(
                svg,
                r#"<path d="M{} {}L{} {}" fill="none" stroke="{glow}" opacity=".15" stroke-width=".65"/>"#,
                sign * dx,
                dy - h,
                sign * (dx - width as f32),
                dy
            )?;
        }
    }
    let scale = deck.scale(n);
    write!(svg, r#"<g transform="scale({scale})">"#)?;
    for (u, v, height) in deck.lots(n) {
        let front = 14 - height;
        write!(
            svg,
            r##"<g transform="translate({u} {v})">
<path d="M-30 0L0 -15L39 3L7 20Z" fill="{shadow}" opacity=".48"/>
<path d="M-28 0L0 14V{front}L-28 -{height}Z" fill="url(#face)" stroke="{top}"/>
<path d="M0 14L28 0V-{height}L0 {front}Z" fill="url(#side)" stroke="{top}"/>
<path d="M-28 -3L0 11L28 -3" fill="none" stroke="{glow}" opacity=".58"/>
"##
        )?;
        for j in 0..(height - 7) / 9 {
            write!(
                svg,
                r#"<g transform="translate(0 {})" stroke="{glow}" fill="none"><path d="M-27 0l27 13.5 27 -13.5" opacity=".44"/><path d="M5 11l9 -4.5" stroke-width="1.5"/><path d="M-24 1.5l2 1m2 1l2 1" stroke="{paper}" stroke-width="1.4"/></g>"#,
                -8 - j * 9
            )?;
        }
        write!(
            svg,
            r##"<g transform="translate(0 -{height})"><path d="M-28 0L0 -14L28 0L0 14Z" fill="url(#roof)" stroke="{glow}"/><path d="M-23 0L0 -11.5L23 0L0 11.5Z" fill="{right}" fill-opacity=".48" stroke="{glow}" stroke-width=".8"/><ellipse cy="1" rx="13" ry="6" fill="{shadow}" opacity=".46"/></g></g>"##
        )?;
    }
    svg.push_str("</g></g></svg>");
    Ok(artwork(svg.into_bytes()))
}

pub(super) type Path = [(f32, f32); 4];
pub(super) fn routes(model: &Model) -> Vec<Path> {
    let mut paths = Vec::new();
    for key in &model.bridges {
        let path = match (model.islands.len(), key.as_str()) {
            (2, "0-1") => [(264., 206.), (353., 250.5), (353., 288.), (473., 252.)],
            (3, "0-1") => [(240., 132.), (345., 132.), (423., 132.), (524., 132.)],
            (3, "0-2") => [(184., 168.), (267., 209.5), (267., 264.), (338., 299.5)],
            (3, "1-2") => [(573., 168.), (493., 208.), (493., 264.), (420., 300.5)],
            _ => continue,
        };
        paths.push(path);
    }
    paths
}
pub(super) fn colors(tone: &str) -> [&'static str; 4] {
    let css = include_str!("../../../../../src/styles.css");
    let (_, colors) = css
        .split_once(&format!(".atlas-{tone} {{"))
        .expect("every built-in Atlas tone has a stylesheet block");
    let colors = colors
        .split('}')
        .next()
        .unwrap_or_default()
        .split(';')
        .filter_map(|s| s.trim().split_once(':'))
        .collect::<BTreeMap<_, _>>();
    [
        colors["--glow"],
        colors["--top"],
        colors["--left"],
        colors["--right"],
    ]
    .map(str::trim)
}
