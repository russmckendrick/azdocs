//! The bundled faces (OFL, `data/fonts`): Inter, which the app and the default
//! theme use, and IBM Plex. The PDF font book loads them ahead of everything
//! else and the PNG rasteriser does the same, so a diagram's labels and a
//! report's body come out of one set of files.
//!
//! The four Inter weights are static instances of the variable font the desktop
//! app embeds (`desktop/gpui/assets/inter.woff2`), because an SVG placed in a
//! PDF and a rasterised one do not agree about variable faces. They leave out
//! the font's contextual alternates (`calt`), which draw the `x` in a name such
//! as `site24x7` as a multiplication sign.

use std::sync::OnceLock;

use include_dir::{Dir, include_dir};
use typst::foundations::Bytes;
use typst::layout::Abs;
use typst::text::{Font, FontInstance, FontVariant, FontVariations};

pub static VENDORED_FONTS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/data/fonts");

/// A weight a chart sets text in, by the file that carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    SemiBold,
    Bold,
}

impl Weight {
    pub fn css(self) -> u16 {
        match self {
            Self::Regular => 400,
            Self::SemiBold => 600,
            Self::Bold => 700,
        }
    }

    fn face(self) -> Option<&'static FontInstance> {
        static FACES: [OnceLock<Option<FontInstance>>; 3] = [const { OnceLock::new() }; 3];
        let (slot, file) = match self {
            Self::Regular => (0, "Inter-Regular.ttf"),
            Self::SemiBold => (1, "Inter-SemiBold.ttf"),
            Self::Bold => (2, "Inter-Bold.ttf"),
        };
        FACES[slot]
            .get_or_init(|| {
                let file = VENDORED_FONTS.get_file(file)?;
                let font = Font::new(Bytes::new(file.contents().to_vec()), 0)?;
                Some(font.instantiate(
                    FontVariant::default(),
                    Abs::pt(10.0),
                    &FontVariations::default(),
                ))
            })
            .as_ref()
    }
}

/// How wide `text` sets at `size`, from the real advances. A theme that names
/// another family still measures in Inter, which is wider than most, so a label
/// fitted here fits there too.
pub fn text_width(text: &str, size: f64, weight: Weight) -> f64 {
    let Some(face) = weight.face() else {
        return text.chars().count() as f64 * size * 0.6;
    };
    let ems: f64 = text
        .chars()
        .map(|ch| {
            face.ttf()
                .glyph_index(ch)
                .and_then(|glyph| face.x_advance(glyph.0))
                .map_or(0.62, |advance| advance.get())
        })
        .sum();
    ems * size
}

/// Break `text` into at most `lines` lines no wider than `width`, after a
/// space, hyphen, slash, dot or underscore. A cut is always marked.
pub fn wrap(text: &str, size: f64, weight: Weight, width: f64, lines: usize) -> Vec<String> {
    if text_width(text, size, weight) <= width {
        return vec![text.to_owned()];
    }
    let mut rest = text.trim();
    let mut out = Vec::new();
    while !rest.is_empty() {
        if out.len() + 1 == lines.max(1) || text_width(rest, size, weight) <= width {
            out.push(cut(rest, size, weight, width));
            break;
        }
        let mut last_break = None;
        let mut fitted = 0;
        for (index, ch) in rest.char_indices() {
            let end = index + ch.len_utf8();
            if text_width(rest[..end].trim_end(), size, weight) > width {
                break;
            }
            fitted = end;
            if matches!(ch, ' ' | '-' | '/' | '_' | '.') {
                last_break = Some(end);
            }
        }
        let at = last_break.unwrap_or(fitted.max(rest.chars().next().map_or(1, char::len_utf8)));
        out.push(rest[..at].trim_end().to_owned());
        rest = rest[at..].trim_start();
    }
    out
}

/// One line no wider than `width`, ending in an ellipsis when it was cut.
pub fn cut(text: &str, size: f64, weight: Weight, width: f64) -> String {
    if text_width(text, size, weight) <= width {
        return text.to_owned();
    }
    let mut kept: String = text.to_owned();
    while kept.pop().is_some() {
        let candidate = format!("{}…", kept.trim_end());
        if text_width(&candidate, size, weight) <= width {
            return candidate;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_text_width_reads_the_bundled_face_and_grows_with_weight() {
        let regular = text_width("Resource groups", 10.0, Weight::Regular);
        let bold = text_width("Resource groups", 10.0, Weight::Bold);

        assert!(regular > 60.0 && regular < 90.0, "{regular}");
        assert!(bold > regular, "bold {bold} regular {regular}");
    }

    #[test]
    fn unit_wrap_breaks_after_a_separator_and_marks_a_cut() {
        let whole = wrap("rg-n4-corp-dwh-prod-uks", 11.0, Weight::Regular, 90.0, 3);
        let short = wrap("rg-n4-corp-dwh-prod-uks", 11.0, Weight::Regular, 60.0, 1);

        assert_eq!(whole.concat(), "rg-n4-corp-dwh-prod-uks");
        assert!(whole.len() > 1 && whole[0].ends_with('-'), "{whole:?}");
        assert_eq!(short.len(), 1);
        assert!(short[0].ends_with('…'), "{short:?}");
    }

    #[test]
    fn unit_wrap_never_exceeds_the_width_when_nothing_can_break() {
        for line in wrap(&"w".repeat(60), 11.0, Weight::Bold, 80.0, 4) {
            assert!(text_width(&line, 11.0, Weight::Bold) <= 80.0, "{line}");
        }
    }
}
