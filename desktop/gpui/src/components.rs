use crate::theme::{palette, words};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        menu::{DropdownMenu, PopupMenuItem},
        scroll::ScrollableElement,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use std::sync::Arc;

pub(crate) fn frame_button(id: &'static str, active: bool, cx: &App) -> Button {
    let p = palette(cx);
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(if active { p.pressed } else { p.lift })
                .foreground(p.ink)
                .hover(p.pressed)
                .active(p.pressed)
                .shadow(false),
        )
        .bg(if active { p.pressed } else { p.lift })
}

pub(crate) fn choice(id: impl Into<ElementId>, selected: bool, cx: &App) -> Button {
    let p = palette(cx);
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(if selected { p.selected } else { p.panel })
                .foreground(if selected { p.accent } else { p.text })
                .hover(if selected { p.selected } else { p.hover })
                .active(p.selected)
                .shadow(false),
        )
        .bg(if selected { p.selected } else { p.panel })
}

pub(crate) fn search(id: &'static str, state: &Entity<InputState>, label: &str) -> Input {
    Input::new(state)
        .id(id)
        .aria_label(label.to_owned())
        .prefix(Icon::new(IconName::Search).small())
        .cleanable(true)
}

pub(crate) fn caption(text: &str, cx: &App) -> Div {
    div()
        .text_color(palette(cx).secondary)
        .text_size(rems(0.7))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_uppercase())
}

pub(crate) fn count(value: usize, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .rounded_md()
        .px_1p5()
        .bg(p.track)
        .text_xs()
        .text_color(p.secondary)
        .child(value.to_string())
}

pub(crate) fn empty(title: &str, detail: &str, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .p_5()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .when(!detail.is_empty(), |v| {
            v.child(
                div()
                    .text_color(palette(cx).secondary)
                    .child(detail.to_owned()),
            )
        })
}

pub(crate) fn artwork(bytes: Vec<u8>) -> Arc<Image> {
    // The Azure pack declares 18px icons. GPUI rasterises at the intrinsic
    // size before it knows about the Retina display or diagram zoom.
    let bytes = if let Ok(svg) = std::str::from_utf8(&bytes)
        && svg.split_once('>').is_some_and(|(tag, _)| {
            tag.contains("viewBox=") && tag.contains(r#"width="18" height="18""#)
        }) {
        svg.replacen(
            r#"width="18" height="18""#,
            r#"width="144" height="144""#,
            1,
        )
        .into_bytes()
    } else {
        bytes
    };
    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes))
}
pub(crate) fn art(icon: &Arc<Image>) -> impl IntoElement {
    img(icon.clone())
        .size_5()
        .flex_none()
        .object_fit(ObjectFit::Contain)
}

pub(crate) fn field(label: &str, value: &str, cx: &App) -> Div {
    let copy = value.to_owned();
    let hint = words(cx).gpui.copy.clone();
    v_flex()
        .gap_1()
        .child(
            h_flex().justify_between().child(caption(label, cx)).child(
                Button::new(SharedString::from(format!("copy-{label}")))
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Copy))
                    .accessibility_label(format!("{hint} · {label}"))
                    .tooltip(hint)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                    }),
            ),
        )
        .child(div().text_xs().child(value.to_owned()))
}

pub(crate) fn picker<T: Clone + 'static>(
    button: Button,
    items: Vec<(String, T, bool)>,
    change: impl Fn(T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let change = std::rc::Rc::new(change);
    button
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu, _, _| {
            for (label, value, selected) in &items {
                let change = change.clone();
                let value = value.clone();
                menu = menu.item(
                    PopupMenuItem::new(label.clone())
                        .checked(*selected)
                        .on_click(move |_, window, cx| change(value.clone(), window, cx)),
                );
            }
            menu.scrollable(true)
        })
}

pub(crate) fn reveal(id: impl Into<ElementId>, content: Div) -> impl IntoElement {
    content.with_animation(id, motion(150), |v, t| {
        v.opacity(0.5 + 0.5 * t).relative().top(px(6. * (1. - t)))
    })
}

pub(crate) fn meter(value: f32, color: Hsla, cx: &App) -> Div {
    div().h_1p5().rounded_full().bg(palette(cx).track).child(
        div()
            .h_full()
            .rounded_full()
            .bg(color)
            .w(relative(value.clamp(0., 1.))),
    )
}

// The stylesheet easing is cubic-bezier(.2,.8,.2,1). Invert x before
// sampling y so native motion also reaches the end of its travel early.
pub(crate) fn motion(ms: u64) -> Animation {
    Animation::new(std::time::Duration::from_millis(ms)).with_easing(|x| {
        if x == 0. || x == 1. {
            return x;
        }
        let (mut low, mut high) = (0., 1.);
        for _ in 0..12 {
            let t = (low + high) / 2.;
            if 0.6 * t * (1. - t) + t * t * t < x {
                low = t
            } else {
                high = t
            }
        }
        let t = (low + high) / 2.;
        (2.4 - 1.8 * t + 0.4 * t * t) * t
    })
}
pub(crate) fn dot(color: Hsla) -> Div {
    div().size_2().flex_none().rounded_full().bg(color)
}
pub(crate) fn section(cx: &App) -> Div {
    v_flex()
        .p_4()
        .gap_3()
        .border_b_1()
        .border_color(palette(cx).line)
}
pub(crate) fn pair(name: &str, value: impl ToString, cx: &App) -> Div {
    h_flex()
        .w_full()
        .gap_2()
        .text_xs()
        .child(
            div()
                .flex_1()
                .text_color(palette(cx).secondary)
                .child(name.to_owned()),
        )
        .child(
            div()
                .max_w(relative(0.58))
                .text_right()
                .child(value.to_string()),
        )
}
pub(crate) fn bar(id: impl Into<ElementId>, value: f32, color: Hsla, cx: &App) -> Div {
    div().rounded_full().h_1().bg(palette(cx).track).child(
        div()
            .rounded_full()
            .h_full()
            .bg(color)
            .with_animation(id, motion(180), move |v, t| {
                v.w(relative(t * value.clamp(0., 1.)))
            }),
    )
}

pub(crate) fn chip(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .px_2()
        .py_1()
        .rounded_md()
        .text_xs()
        .text_color(color)
        .bg(color.opacity(0.12))
        .child(text.into())
}

pub(crate) fn ring(value: String, title: &str, parts: Vec<(usize, Hsla)>, cx: &App) -> Div {
    let p = palette(cx);
    let total = parts.iter().map(|v| v.0).sum::<usize>().max(1) as f32;
    let segments = parts.clone();
    let id = SharedString::from(format!(
        "ring-{title}-{value}-{:?}",
        parts.iter().map(|v| v.0).collect::<Vec<_>>()
    ));
    v_flex()
        .items_center()
        .justify_center()
        .relative()
        .size(px(132.))
        .child(
            div()
                .absolute()
                .size_full()
                .with_animation(id, motion(180), move |v, t| {
                    let parts = segments.clone();
                    v.child(
                        canvas(
                            |_, _, _| (),
                            move |b, _, win, _| {
                                let mut from = 0.;
                                for (n, color) in &parts {
                                    if *n == 0 {
                                        continue;
                                    }
                                    let span = t * std::f32::consts::TAU * (*n as f32 / total);
                                    let mut path = PathBuilder::stroke(px(10.));
                                    let steps = (span * 22.).ceil().max(1.) as usize;
                                    let gap = if parts.len() > 1 {
                                        0.016_f32.min(span * 0.1)
                                    } else {
                                        0.
                                    };
                                    for i in 0..=steps {
                                        let a = from
                                            + gap
                                            + (span - 2. * gap) * i as f32 / steps as f32;
                                        let at = b.center()
                                            + point(px(59. * a.sin()), px(-59. * a.cos()));
                                        if i == 0 {
                                            path.move_to(at)
                                        } else {
                                            path.line_to(at)
                                        }
                                    }
                                    if let Ok(path) = path.build() {
                                        win.paint_path(path, *color)
                                    }
                                    from += span;
                                }
                            },
                        )
                        .size_full(),
                    )
                }),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
        .child(
            div()
                .text_xs()
                .text_color(p.secondary)
                .child(title.to_owned()),
        )
}
pub(crate) fn humanize(name: &str) -> String {
    let s = name.replace(['_', '-'], " ");
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
}

pub(crate) fn subscription_art() -> Arc<Image> {
    artwork(
        include_bytes!("../../../data/icons/general/10002-icon-service-Subscriptions.svg").to_vec(),
    )
}

pub(crate) fn group_art() -> Arc<Image> {
    artwork(
        include_bytes!("../../../data/icons/general/10007-icon-service-Resource-Groups.svg")
            .to_vec(),
    )
}

// The scrollbar copies layout styles onto its wrapper. Give only the outer
// column a fractional width or the scroll surface gets that fraction twice.
pub(crate) fn rail(
    id: impl Into<ElementId>,
    fraction: f32,
    min: f32,
    content: impl IntoElement,
) -> Div {
    div()
        .flex_none()
        .w(relative(fraction))
        .min_w(px(min))
        .child(
            div()
                .id(id)
                .size_full()
                .overflow_y_scrollbar()
                .child(content),
        )
}
pub(crate) fn primary(id: &'static str) -> Button {
    Button::new(id).primary()
}
