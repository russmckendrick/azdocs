//! What the two Reports & IaC views share: a picture to pick an export by, and the
//! column of choices beside the pictures.
use super::*;
use gpui_kit::component::button::ButtonCustomVariant;
use std::path::Path;

/// The column of choices beside the pictures.
const OPTIONS: f32 = 304.;
/// The most a picker takes of its row, so a long name leaves the label room.
const PICKER: f32 = 168.;

/// The shadow of a page that lies on the canvas, or is lifted off it.
pub(super) fn page_shadow(lifted: bool) -> Vec<BoxShadow> {
    let (down, blur, strength) = if lifted {
        (12., 26., 0.3)
    } else {
        (6., 14., 0.18)
    };
    vec![
        BoxShadow::new(px(0.), px(1.), black().opacity(0.12)).blur_radius(px(2.)),
        BoxShadow::new(px(0.), px(down), black().opacity(strength)).blur_radius(px(blur)),
    ]
}

/// The ring around a picture, which says that it is the one picked.
pub(super) fn framed(picture: impl IntoElement, corner: f32, active: bool, cx: &App) -> Div {
    div()
        .w_full()
        .p(px(4.))
        .rounded(px(corner + 6.))
        .border(px(3.))
        .border_color(if active {
            palette(cx).fill
        } else {
            transparent_black()
        })
        .child(picture)
}

/// The press of a whole picture. It lies over the picture and not around it: a
/// button clips what it holds, and that would cut the shadow off.
pub(super) fn press(
    id: impl Into<ElementId>,
    corner: f32,
    active: bool,
    label: String,
    cx: &App,
) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(palette(cx).text)
                .hover(transparent_black())
                .active(transparent_black())
                .shadow(false),
        )
        .absolute()
        .inset_0()
        .size_full()
        .rounded(px(corner + 6.))
        .toggled(active)
        .accessibility_label(label)
}

/// What is picked, at the head of the column.
pub(super) fn heading(title: &str, detail: &str, cx: &App) -> Div {
    v_flex()
        .px_1()
        .gap_1()
        .child(
            div()
                .text_size(px(20.))
                .line_height(px(26.))
                .font_weight(FontWeight::BOLD)
                .child(title.to_owned()),
        )
        .child(
            div()
                .whitespace_normal()
                .text_color(palette(cx).secondary)
                .child(detail.to_owned()),
        )
}

/// Small print that takes as many lines as it needs.
pub(super) fn quiet(text: &str, cx: &App) -> Div {
    div()
        .whitespace_normal()
        .child(caption(text, cx).font_weight(FontWeight::NORMAL))
}

/// A name on the left and what is chosen for it on the right.
pub(super) fn setting(name: &str, value: impl IntoElement) -> AnyElement {
    h_flex()
        .min_h(px(42.))
        .gap_3()
        .justify_between()
        .child(div().min_w_0().truncate().child(name.to_owned()))
        .child(div().flex_none().max_w(px(PICKER)).child(value))
        .into_any_element()
}

/// The button of a picker in a [`setting`].
pub(super) fn picked(id: &'static str, value: String) -> Button {
    plain(id)
        .small()
        .max_w(px(PICKER))
        .tooltip(value.clone())
        .child(div().min_w_0().truncate().child(value))
}

/// The column: the choices scroll, and what acts on them stays in reach.
pub(super) fn column(id: &'static str, choices: Div, foot: Div, cx: &App) -> Div {
    v_flex()
        .flex_none()
        .w(px(OPTIONS))
        .h_full()
        .child(
            div().flex_1().min_h_0().child(
                div()
                    .id(id)
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(choices.w_full().px_4().py_5().gap_5()),
            ),
        )
        .child(div().flex_none().h(HAIR).bg(palette(cx).line))
        .child(foot.flex_none().px_4().py_3().gap_2p5())
}

/// Where the files go, with the button that changes it.
pub(super) fn destination(folder: Option<&Path>, choose: Button, cx: &App) -> Div {
    let t = &words(cx).desktop.exports;
    h_flex()
        .gap_2()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(quiet(&t.destination, cx))
                .child(
                    div()
                        .truncate()
                        .child(folder.map_or_else(|| t.not_selected.clone(), file_name)),
                ),
        )
        .child(
            choose
                .when_some(folder, |v, path| v.tooltip(path.display().to_string()))
                .label(t.choose_folder.clone()),
        )
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// That files were written, and how many.
pub(super) fn written(count: usize, cx: &App) -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(
            Icon::new(IconName::Check)
                .small()
                .text_color(palette(cx).success),
        )
        .child(azdocs::labels::fill(
            words(cx).desktop.exports.exported.pick(count),
            &[("count", &count)],
        ))
}

type Choices = Vec<(String, Option<usize>, bool)>;

pub(super) fn subscriptions(e: &Estate, on: Option<usize>, any: &str) -> Choices {
    std::iter::once((any.to_owned(), None, on.is_none()))
        .chain(
            e.subscriptions
                .iter()
                .enumerate()
                .map(|(i, sub)| (sub.name.clone(), Some(i), on == Some(i))),
        )
        .collect()
}

/// The groups of a subscription, or every group with its subscription's name.
pub(super) fn groups(
    e: &Estate,
    subscription: Option<usize>,
    on: Option<usize>,
    any: &str,
) -> Choices {
    let inside = subscription.map(|i| &e.subscriptions[i].id);
    let all = e.groups.iter().enumerate();
    std::iter::once((any.to_owned(), None, on.is_none()))
        .chain(
            all.filter(|(_, group)| inside.is_none_or(|id| *id == group.subscription))
                .map(|(i, group)| {
                    let name = if inside.is_some() {
                        group.name.clone()
                    } else {
                        let place = e
                            .subscriptions
                            .iter()
                            .find(|sub| sub.id == group.subscription)
                            .map_or(&group.subscription, |sub| &sub.name);
                        format!("{} · {place}", group.name)
                    };
                    (name, Some(i), on == Some(i))
                }),
        )
        .collect()
}
