use std::{
    env, fs,
    path::{Path, PathBuf},
};

use azdocs::diagram::png;

#[test]
fn unit_rasterises_every_mark_asset_when_svg_is_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/marks/assets");
    let mut assets = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "svg"))
        .collect::<Vec<_>>();
    assets.sort();

    assert_eq!(assets.len(), 13, "all documented SVG variants are present");

    let preview_dir = env::var_os("AZDOCS_MARK_PREVIEW_DIR").map(PathBuf::from);
    if let Some(directory) = &preview_dir {
        fs::create_dir_all(directory).unwrap();
    }
    let preview_scale = env::var("AZDOCS_MARK_PREVIEW_SCALE")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.25);

    for asset in assets {
        let svg = fs::read_to_string(&asset).unwrap();
        // Everything but the backgrounds sits on somebody else's surface. On
        // white, the marks for dark surfaces would vanish.
        let rasterise = if asset
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .starts_with("azdocs-background-")
        {
            png::from_svg
        } else {
            png::from_svg_transparent
        };
        let rendered = rasterise(&svg, preview_scale)
            .unwrap_or_else(|error| panic!("{} did not rasterise: {error}", asset.display()));
        assert!(
            rendered.starts_with(&[0x89, b'P', b'N', b'G']),
            "{} did not produce PNG data",
            asset.display()
        );
        if let Some(directory) = &preview_dir {
            let filename = format!("{}.png", asset.file_stem().unwrap().to_string_lossy());
            fs::write(directory.join(filename), rendered).unwrap();
        }
    }
}

/// The outlines of the sheets, which the generator writes the same way in every
/// file. A hand edit to one file, or a change to the drawing, shows up here.
const FRONT: &str = "M30.25 15.41A7 7 0 0 1 36.75 11L45.98 11";
const MIDDLE: &str = "M34.3 17.64A5 5 0 0 1 39.02 11L48.25 11";
const BACK: &str = "M50.3 17.64A5 5 0 0 1 55.02 11L64.25 11";
const SIGNAL: &str = "<circle cx=\"42.5\" cy=\"80\" r=\"9\"";

fn asset(filename: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/marks/assets");
    fs::read_to_string(root.join(filename)).unwrap()
}

#[test]
fn unit_mark_keeps_three_sheets_and_the_signal_when_drawn_large() {
    for filename in [
        "azdocs-mark-primary.svg",
        "azdocs-mark-reversed.svg",
        "azdocs-mark-mono-ink.svg",
        "azdocs-mark-mono-paper.svg",
        "azdocs-app-icon-light.svg",
        "azdocs-app-icon-dark.svg",
        "azdocs-lockup-primary.svg",
        "azdocs-lockup-reversed.svg",
        "azdocs-background-light.svg",
        "azdocs-background-dark.svg",
    ] {
        let svg = asset(filename);
        for (part, outline) in [
            ("front sheet", FRONT),
            ("middle sheet", MIDDLE),
            ("back sheet", BACK),
            ("signal", SIGNAL),
        ] {
            assert!(svg.contains(outline), "{filename} changed the {part}");
        }
    }
}

#[test]
fn unit_mark_drops_the_back_sheet_when_drawn_small() {
    for filename in [
        "azdocs-mark-small-primary.svg",
        "azdocs-mark-small-reversed.svg",
        "azdocs-favicon.svg",
    ] {
        let svg = asset(filename);
        assert!(svg.contains("sheet-front") && svg.contains("sheet-middle"));
        assert!(!svg.contains("sheet-back"), "{filename} has a third sheet");
    }
}

/// A blur becomes a bitmap in PDF, and a font would have to be installed.
#[test]
fn unit_marks_use_no_filters_or_live_text_when_generated() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/marks/assets");
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let svg = fs::read_to_string(&path).unwrap();
        for element in ["<filter", "<text", "<image"] {
            assert!(!svg.contains(element), "{} has {element}", path.display());
        }
    }
}
