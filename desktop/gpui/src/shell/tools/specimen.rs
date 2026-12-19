//! Miniature pages use the same resolved theme and artwork as the offline writer.
use super::*;
use azdocs::report::theme::{CoverStyle, TableStyle, ThemePack, ThemeTokens};

pub(super) struct Specimen {
    pub name: String,
    pub title: String,
    pub description: String,
    pub pages: Arc<Image>,
}

impl Specimen {
    pub fn load(branding: &azdocs::config::BrandingConfig) -> Vec<Self> {
        let Ok(pack) = ThemePack::load() else {
            return vec![];
        };
        pack.names()
            .into_iter()
            .filter_map(|name| {
                let tokens = pack
                    .resolve(name, &branding.primary_color, &branding.accent_color)
                    .ok()?;
                let pages = artwork(spread(&tokens).into_bytes());
                Some(Self {
                    name: name.to_string(),
                    title: if tokens.title.is_empty() {
                        humanize(name)
                    } else {
                        tokens.title
                    },
                    description: tokens.description,
                    pages,
                })
            })
            .collect()
    }
}
fn spread(tokens: &ThemeTokens) -> String {
    let p = &tokens.palette;
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="580" height="396" viewBox="0 0 290 198">"#,
    );
    let rect = |x, y, w, h, color: &str| {
        format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{color}"/>"#)
    };
    svg += &rect(0, 0, 140, 198, &p.surface);
    svg += &rect(150, 0, 140, 198, &p.surface);
    if let Some(art) = &tokens.cover_background_svg {
        if let Some((_, body)) = art.split_once("<svg").and_then(|(_, s)| s.split_once('>')) {
            svg += r#"<svg width="140" height="198" viewBox="0 0 2100 2970">"#;
            svg += body;
        }
    } else if tokens.layout.cover != CoverStyle::Editorial {
        svg += &rect(
            0,
            0,
            140,
            if tokens.layout.cover == CoverStyle::Band {
                72
            } else {
                198
            },
            &p.band,
        );
    }
    let (x, y, color) = match tokens.layout.cover {
        CoverStyle::Editorial => (29, 83, &p.ink),
        CoverStyle::Band => (16, 35, &p.on_band),
        CoverStyle::Block => (16, 83, &p.on_band),
    };
    svg += &rect(x, y, 82, 6, color);
    svg += &rect(x, y + 13, 58, 3, color);
    svg += &rect(164, 14, 112, 2, &p.rule);
    svg += &rect(164, 28, 72, 5, &p.primary);
    for i in 0..3 {
        if tokens.layout.stat == azdocs::report::theme::StatStyle::Card {
            svg += &rect(164 + i * 38, 44, 34, 18, &p.primary_tint);
        }
        svg += &rect(167 + i * 38, 49, 19, 4, &p.ink);
    }
    let head = match tokens.layout.table {
        TableStyle::Banded => &p.primary_tint,
        TableStyle::Hairline => &p.rule,
        TableStyle::SolidHeader => &p.primary,
    };
    svg += &rect(164, 78, 112, 7, head);
    for i in 0..5 {
        if i % 2 == 0 && tokens.layout.zebra_rows {
            svg += &rect(164, 86 + i * 8, 112, 7, &p.zebra);
        }
        svg += &rect(164, 93 + i * 8, 112, 1, &p.rule);
    }
    for (x, color) in [(164, &p.severity.high.text), (190, &p.severity.medium.text)] {
        svg += &rect(x, 144, 18, 5, color);
    }
    svg += "</svg>";
    svg
}
