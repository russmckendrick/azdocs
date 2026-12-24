use super::*;

fn part(label: &str, count: usize) -> Part {
    Part {
        label: label.to_owned(),
        count,
        color: "#447ff5".to_owned(),
    }
}

fn parse(figure: &Figure) -> usvg::Tree {
    usvg::Tree::from_str(&figure.svg, &usvg::Options::default()).expect("a figure is valid SVG")
}

fn samples() -> Vec<Panel> {
    vec![
        Panel::new(
            "Split",
            Chart::Split {
                parts: vec![part("Compute", 83), part("Other", 1)],
            },
        )
        .note("A note & a <caveat>"),
        Panel::new(
            "Stacks",
            Chart::Stacks {
                rows: vec![Stack {
                    label: "sub-a".to_owned(),
                    value: "3".to_owned(),
                    parts: vec![(2, "#447ff5".to_owned()), (1, "#15a58e".to_owned())],
                }],
                thickness: 12.0,
                full: false,
                legend: vec![("Compute".to_owned(), "#447ff5".to_owned())],
            },
        ),
        Panel::new(
            "Bars",
            Chart::Bars {
                rows: vec![Bar {
                    label: "A long label that needs to wrap over two lines".to_owned(),
                    detail: "detail".to_owned(),
                    value: "+4.2".to_owned(),
                    length: 1.0,
                    rest: 2.0,
                    color: "#0a7aef".to_owned(),
                }],
            },
        ),
        Panel::new(
            "Heat",
            Chart::Heat {
                columns: vec![("High".to_owned(), "#ff3b30".to_owned())],
                rows: vec![("rg-a".to_owned(), vec![4]), ("rg-b".to_owned(), vec![0])],
            },
        ),
        Panel::new(
            "Pairs",
            Chart::Pairs {
                names: vec!["vnet-a".to_owned(), "vnet-b".to_owned()],
                pairs: vec![(0, 1)],
                color: "#ff9500".to_owned(),
            },
        ),
        Panel::new(
            "Ring",
            Chart::Ring {
                share: 0.47,
                value: "47%".to_owned(),
                detail: "37 of 80".to_owned(),
                color: "#0a7aef".to_owned(),
            },
        ),
        Panel::new(
            "Spans",
            Chart::Spans {
                headings: ["Network".into(), "In subnets".into(), "Overlaps".into()],
                rows: vec![Span {
                    label: "vnet-a".to_owned(),
                    detail: "10.0.0.0/16".to_owned(),
                    pieces: vec![(0.0, 0.004), (0.999, 0.5)],
                    value: "1%".to_owned(),
                    flag: "2".to_owned(),
                    flagged: true,
                }],
                color: "#0a7aef".to_owned(),
                flag_color: "#ff9500".to_owned(),
            },
        ),
        Panel::new(
            "Map",
            Chart::Map {
                locations: vec![crate::report::NameCount {
                    name: "uksouth".to_owned(),
                    display: "UK South".to_owned(),
                    count: 283,
                }],
            },
        ),
        Panel::new(
            "Columns",
            Chart::Columns {
                columns: vec![("Jan".to_owned(), 2), ("Feb".to_owned(), 0)],
                color: "#0a7aef".to_owned(),
            },
        ),
    ]
}

#[test]
fn unit_every_chart_draws_valid_svg_the_width_of_the_text_column() {
    let tokens = ThemeTokens::default();

    for panel in samples() {
        let title = panel.title.clone();
        let figure = row(&tokens, &[panel]);

        let size = parse(&figure).size();
        assert_eq!(size.width(), WIDTH as f32, "{title}");
        assert!(
            (size.height() - figure.height as f32).abs() < 0.01,
            "{title}"
        );
        assert!(
            figure.alt.starts_with(&format!("{title}: ")),
            "{}",
            figure.alt
        );
    }
}

#[test]
fn unit_nothing_is_drawn_outside_the_figure() {
    let tokens = ThemeTokens::default();

    for panel in samples() {
        let title = panel.title.clone();
        let figure = row(&tokens, &[panel.clone(), panel]);

        let bounds = parse(&figure).root().abs_stroke_bounding_box();
        assert!(bounds.left() >= -0.5 && bounds.top() >= -0.5, "{title}");
        assert!(bounds.right() <= WIDTH as f32 + 0.5, "{title}: {bounds:?}");
        assert!(bounds.bottom() <= figure.height as f32 + 0.5, "{title}");
    }
}

#[test]
fn unit_panels_in_a_row_share_the_tallest_height() {
    let tokens = ThemeTokens::default();
    let all = samples();

    let ring = row(&tokens, &all[5..6]).height;
    let split = row(&tokens, &all[..1]).height;
    let both = row(&tokens, &[all[5].clone(), all[0].clone()]).height;

    assert!(both >= ring.max(split) - 0.01, "{both} {ring} {split}");
}

#[test]
fn unit_segments_keep_a_sliver_for_a_tiny_part_without_growing_the_bar() {
    let lengths = draw::segments_for_test(&[1000, 1, 0], 1001, 300.0);

    assert!(lengths[1] >= 3.0, "{lengths:?}");
    assert_eq!(lengths[2], 0.0);
    assert!(
        (lengths.iter().sum::<f64>() - 298.0).abs() < 0.01,
        "{lengths:?}"
    );
}

#[test]
fn unit_a_figure_is_the_same_bytes_every_time() {
    let tokens = ThemeTokens::default();

    assert_eq!(row(&tokens, &samples()[..2]), row(&tokens, &samples()[..2]));
}

fn tokens() -> ThemeTokens {
    crate::report::theme::ThemePack::builtin()
        .unwrap()
        .resolve("azure", "#0078d4", "#50e6ff")
        .unwrap()
}

fn bars(rows: usize) -> Panel {
    Panel::new(
        "Bars",
        Chart::Bars {
            rows: (0..rows)
                .map(|n| Bar {
                    label: format!("row {n}"),
                    detail: String::new(),
                    value: n.to_string(),
                    length: n as f64,
                    rest: 0.0,
                    color: "#0a7aef".to_owned(),
                })
                .collect(),
        },
    )
}

fn texts(drawing: &Drawing) -> Vec<&str> {
    drawing
        .marks
        .iter()
        .filter_map(|mark| match mark {
            Mark::Text { value, .. } => Some(value.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn unit_fit_leaves_out_rows_and_says_so_when_there_is_no_room() {
    let drawing = fit(
        &tokens(),
        "#ffffff",
        &[bars(40)],
        (300.0, 200.0),
        &|shown, total| format!("{shown}/{total}"),
    );
    let shown = texts(&drawing)
        .iter()
        .filter(|text| text.starts_with("row "))
        .count();
    assert!(drawing.height < 200.01, "{}", drawing.height);
    assert!((3..40).contains(&shown), "{shown}");
    assert!(texts(&drawing).contains(&format!("{shown}/40").as_str()));
}

#[test]
fn unit_fit_keeps_quiet_when_the_title_says_it_is_partial() {
    let drawing = fit(
        &tokens(),
        "#ffffff",
        &[bars(40).partial()],
        (300.0, 200.0),
        &|_, _| "cut".to_owned(),
    );
    assert!(!texts(&drawing).contains(&"cut"));
}

#[test]
fn unit_fit_gives_spare_room_to_the_rows() {
    let height = |room: f64| {
        fit(&tokens(), "#ffffff", &[bars(4)], (300.0, room), &|_, _| {
            String::new()
        })
        .height
    };
    assert!(height(220.0) > height(130.0));
    assert!(height(5000.0) < 340.0, "rows are not pulled apart for ever");
}

#[test]
fn unit_fit_draws_a_tall_map_narrower_and_in_the_middle() {
    let map = Panel::new(
        "",
        Chart::Map {
            locations: vec![crate::report::NameCount {
                name: "uksouth".to_owned(),
                display: "UK South".to_owned(),
                count: 4,
            }],
        },
    );
    let drawing = fit(&tokens(), "#ffffff", &[map], (800.0, 200.0), &|_, _| {
        String::new()
    });
    let Some(Mark::Map { x, width, .. }) = drawing
        .marks
        .iter()
        .find(|mark| matches!(mark, Mark::Map { .. }))
    else {
        panic!("no map was drawn");
    };
    assert!(drawing.height < 200.01);
    assert!((x + width / 2.0 - 400.0).abs() < 1.0);
}

#[test]
fn unit_fit_keeps_a_ring_inside_a_narrow_panel() {
    let ring = Panel::new(
        "Score",
        Chart::Ring {
            share: 0.4,
            value: "40%".to_owned(),
            detail: "4 of 10".to_owned(),
            color: "#0a7aef".to_owned(),
        },
    );
    let drawing = fit(&tokens(), "#ffffff", &[ring], (120.0, 400.0), &|_, _| {
        String::new()
    });
    let Some(Mark::Ring {
        cx, radius, stroke, ..
    }) = drawing
        .marks
        .iter()
        .find(|mark| matches!(mark, Mark::Ring { .. }))
    else {
        panic!("no ring was drawn");
    };
    assert!(
        cx - radius - stroke / 2.0 >= -0.01,
        "{cx} {radius} {stroke}"
    );
}

#[test]
fn unit_fit_sets_a_long_title_smaller_before_cutting_it() {
    let mut panel = bars(2);
    panel.title = "Policy checks passed".to_owned();
    let drawing = fit(&tokens(), "#ffffff", &[panel], (140.0, 400.0), &|_, _| {
        String::new()
    });
    assert!(texts(&drawing).contains(&"Policy checks passed"));
}

#[test]
fn unit_extent_grows_from_one_row_to_every_row_spread_out() {
    let [floor, least, natural, most] = extent(&tokens(), &[bars(12)], 300.0);
    assert!(floor < least && least < natural && natural < most);
}
