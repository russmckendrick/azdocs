use crate::theme::{Palette, palette, words};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Icon, Sizable,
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
use std::{ops::Range, sync::Arc};

pub(crate) fn navigation_label(icon: IconName, title: &str) -> Div {
    h_flex()
        .w_full()
        .gap_2()
        .child(Icon::new(icon).small())
        .child(div().flex_1().min_w_0().truncate().child(title.to_owned()))
}

pub(crate) fn frame_button(id: &'static str, active: bool, cx: &App) -> Button {
    let p = palette(cx);
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(if active { p.pressed } else { p.navy })
                .foreground(p.ink)
                .hover(if active { p.pressed } else { p.lift })
                .active(p.pressed)
                .shadow(false),
        )
        .bg(if active { p.pressed } else { p.navy })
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

/// The denominator is the matching set before selecting one of the signals.
pub(crate) fn count_filter(
    id: impl Into<ElementId>,
    selected: bool,
    name: &str,
    n: usize,
    total: usize,
    color: Hsla,
    cx: &App,
) -> Button {
    let description = format!("{name} · {n}");
    choice(id, selected, cx)
        .small()
        .toggled(selected)
        .flex_1()
        .min_w_0()
        .h_auto()
        .px_2()
        .py_1()
        .accessibility_label(description.clone())
        .tooltip(description)
        .child(
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    h_flex()
                        .gap_1()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(rems(0.8125))
                                .child(name.to_owned()),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(n.to_string()),
                        ),
                )
                .child(meter(n as f32 / total.max(1) as f32, color, cx).h_1()),
        )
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
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_owned())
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

pub(crate) fn severity_color(severity: &str, cx: &App) -> Hsla {
    let p = palette(cx);
    match severity {
        "high" | "critical" => p.danger,
        "medium" => p.warning,
        "low" => p.info,
        _ => p.secondary,
    }
}

pub(crate) fn change_color(kind: &str, cx: &App) -> Hsla {
    let p = palette(cx);
    match kind {
        "added" | "new" => p.success,
        "changed" => p.accent,
        "removed" | "resolved" => p.danger,
        _ => p.secondary,
    }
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
                    .xsmall()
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

pub(crate) fn code_block(id: impl Into<ElementId>, label: &str, value: &str, cx: &App) -> Div {
    let p = palette(cx);
    let copy = value.to_owned();
    let hint = words(cx).gpui.copy.clone();
    let mono = cx.theme().mono_font_family.clone();
    v_flex()
        .w_full()
        .gap_1()
        .rounded_md()
        .border_1()
        .border_color(p.line)
        .bg(p.track)
        .px_2p5()
        .py_2()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .gap_2()
                .child(caption(label, cx))
                .child(
                    Button::new(id)
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::Copy))
                        .accessibility_label(format!("{hint} · {label}"))
                        .tooltip(hint)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        }),
                ),
        )
        .child(
            div()
                .w_full()
                .font_family(mono)
                .text_xs()
                .text_color(p.text)
                .whitespace_normal()
                .child(styled_code(value, p)),
        )
}

fn looks_like_json(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed.starts_with('{') || trimmed.starts_with('[')
}

fn styled_code(value: &str, p: Palette) -> AnyElement {
    if looks_like_json(value) {
        let highlights = highlight_json(value, p);
        StyledText::new(value.to_owned())
            .with_highlights(highlights)
            .into_any_element()
    } else {
        value.to_owned().into_any_element()
    }
}

fn highlight_json(text: &str, p: Palette) -> Vec<(Range<usize>, HighlightStyle)> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    let key_style = HighlightStyle {
        color: Some(p.accent),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    let string_style = HighlightStyle {
        color: Some(p.success),
        ..Default::default()
    };
    let number_style = HighlightStyle {
        color: Some(p.warning),
        ..Default::default()
    };
    let bool_style = HighlightStyle {
        color: Some(p.governance),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    let null_style = HighlightStyle {
        color: Some(p.secondary),
        font_style: Some(FontStyle::Italic),
        ..Default::default()
    };
    let punct_style = HighlightStyle {
        color: Some(p.secondary),
        ..Default::default()
    };

    while i < len {
        let b = bytes[i];
        match b {
            b'"' => {
                let start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' {
                        i += 1;
                        if i < len {
                            i += text[i..].chars().next().map_or(1, char::len_utf8);
                        }
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                let mut peek = i;
                while peek < len && bytes[peek].is_ascii_whitespace() {
                    peek += 1;
                }
                let style = if peek < len && bytes[peek] == b':' {
                    key_style
                } else {
                    string_style
                };
                out.push((start..i, style));
            }
            b'{' | b'}' | b'[' | b']' | b':' | b',' => {
                out.push((i..i + 1, punct_style));
                i += 1;
            }
            b'-' | b'0'..=b'9' => {
                let start = i;
                i += 1;
                while i < len && matches!(bytes[i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                {
                    i += 1;
                }
                out.push((start..i, number_style));
            }
            b't' if bytes[i..].starts_with(b"true") && is_json_delim(bytes, i + 4) => {
                out.push((i..i + 4, bool_style));
                i += 4;
            }
            b'f' if bytes[i..].starts_with(b"false") && is_json_delim(bytes, i + 5) => {
                out.push((i..i + 5, bool_style));
                i += 5;
            }
            b'n' if bytes[i..].starts_with(b"null") && is_json_delim(bytes, i + 4) => {
                out.push((i..i + 4, null_style));
                i += 4;
            }
            _ => {
                i += text[i..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    out
}

fn is_json_delim(bytes: &[u8], pos: usize) -> bool {
    pos >= bytes.len()
        || bytes[pos].is_ascii_whitespace()
        || matches!(bytes[pos], b',' | b'}' | b']' | b':')
}

pub(crate) fn disclosure(
    id: impl Into<ElementId>,
    label: &str,
    badge: Option<usize>,
    open: bool,
    cx: &App,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .w_full()
        .justify_start()
        .icon(Icon::new(if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        }))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label.to_owned()),
                )
                .when_some(badge.filter(|&n| n > 0), |row, n| row.child(count(n, cx))),
        )
        .on_click(toggle)
}

#[derive(IntoElement)]
pub(crate) struct CodeDisclosure {
    id: SharedString,
    label: String,
    value: String,
}

pub(crate) fn code_disclosure(
    id: impl Into<SharedString>,
    label: impl Into<String>,
    value: impl Into<String>,
) -> CodeDisclosure {
    CodeDisclosure {
        id: id.into(),
        label: label.into(),
        value: value.into(),
    }
}

impl RenderOnce for CodeDisclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let open = *state.read(cx);
        let toggle_state = state.clone();
        v_flex()
            .w_full()
            .gap_1p5()
            .child(disclosure(
                SharedString::from(format!("toggle-{}", self.id)),
                &self.label,
                None,
                open,
                cx,
                move |_, _, cx| {
                    toggle_state.update(cx, |v, cx| {
                        *v = !*v;
                        cx.notify();
                    });
                },
            ))
            .when(open, |v| {
                v.child(code_block(
                    SharedString::from(format!("body-{}", self.id)),
                    &self.label,
                    &self.value,
                    cx,
                ))
            })
    }
}

pub(crate) enum MenuEntry<T> {
    Section(String),
    Separator,
    Item {
        label: String,
        value: T,
        selected: bool,
    },
}

pub(crate) fn grouped_picker<T: Clone + 'static>(
    button: Button,
    entries: Vec<MenuEntry<T>>,
    change: impl Fn(T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let change = std::rc::Rc::new(change);
    button
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu, _, _| {
            for entry in &entries {
                match entry {
                    MenuEntry::Section(title) => {
                        menu = menu.label(title.clone());
                    }
                    MenuEntry::Separator => {
                        menu = menu.separator();
                    }
                    MenuEntry::Item {
                        label,
                        value,
                        selected,
                    } => {
                        let change = change.clone();
                        let value = value.clone();
                        menu = menu.item(
                            PopupMenuItem::new(label.clone())
                                .checked(*selected)
                                .on_click(move |_, window, cx| change(value.clone(), window, cx)),
                        );
                    }
                }
            }
            menu.scrollable(true)
        })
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

pub(crate) fn humanize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev = None;
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' || c == '-' || c.is_whitespace() {
            prev = None;
            continue;
        }
        let boundary = prev.is_none_or(|p: char| {
            c.is_uppercase() && (p.is_lowercase() || chars.peek().is_some_and(|v| v.is_lowercase()))
        });
        if !out.is_empty() && boundary {
            out.push(' ');
        }
        if out.is_empty() {
            out.extend(c.to_uppercase());
        } else if boundary && c.is_uppercase() && chars.peek().is_some_and(|v| v.is_lowercase()) {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        prev = Some(c);
    }
    out
}

// Keep product names and abbreviations consistent in generated column and query labels.
pub(crate) fn display_key(name: &str, cx: &App) -> String {
    let terms = &words(cx).gpui.terms;
    humanize(name)
        .split_whitespace()
        .map(|key| terms.get(&key.to_lowercase()).map_or(key, String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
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

pub(crate) fn iac_art(format: azdocs::cli::IacFormat) -> Arc<Image> {
    use std::sync::OnceLock;
    static BICEP: OnceLock<Arc<Image>> = OnceLock::new();
    static TERRAFORM: OnceLock<Arc<Image>> = OnceLock::new();
    static AZCLI: OnceLock<Arc<Image>> = OnceLock::new();

    match format {
        azdocs::cli::IacFormat::Bicep | azdocs::cli::IacFormat::All => BICEP
            .get_or_init(|| {
                artwork(
                    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<path fill="#0078D4" d="M4.2 15.4 L8.9 5.3 C9.5 4.1 10.7 3.6 11.9 4.1 L14.7 5.4 C15.7 5.9 16.1 7.1 15.5 8.1 L12.4 13.4 Z"/>
<path fill="#32BEDD" d="M10.4 12.6 C12.4 9.9 16.4 9.6 19.1 11.5 C20.7 12.6 21.3 14.7 20.5 16.5 L18.4 19.4 Z"/>
<path fill="#50E6FF" d="M4.2 15.4 C3.5 17.3 4.6 19.4 6.7 19.4 H18.4 C19.8 19.4 20.9 18.2 20.5 16.5 L12.4 13.4 Z"/>
</svg>"##
                        .to_vec(),
                )
            })
            .clone(),
        azdocs::cli::IacFormat::Terraform => TERRAFORM
            .get_or_init(|| {
                artwork(
                    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<polygon fill="#7B42BC" points="2.6,2.2 8.2,5.4 8.2,11.6 2.6,8.4"/>
<polygon fill="#7B42BC" points="9.2,5.9 14.8,9.1 14.8,15.3 9.2,12.1"/>
<polygon fill="#7B42BC" points="9.2,13.1 14.8,16.3 14.8,22.5 9.2,19.3"/>
<polygon fill="#5C4EE5" points="15.8,9.1 21.4,5.9 21.4,12.1 15.8,15.3"/>
</svg>"##
                        .to_vec(),
                )
            })
            .clone(),
        azdocs::cli::IacFormat::Azcli => AZCLI
            .get_or_init(|| {
                artwork(
                    include_bytes!("../../../data/icons/other/00559-icon-service-Azure-Cloud-Shell.svg")
                        .to_vec(),
                )
            })
            .clone(),
    }
}

pub(crate) fn iac_icon(format: azdocs::cli::IacFormat) -> Img {
    img(iac_art(format))
        .size_4()
        .flex_none()
        .object_fit(ObjectFit::Contain)
}

pub(crate) fn azdocs_mark() -> Img {
    use std::sync::OnceLock;
    static MARK: OnceLock<Arc<Image>> = OnceLock::new();
    let image = MARK
        .get_or_init(|| {
            artwork(include_bytes!("../../../docs/marks/assets/azdocs-mark-reversed.svg").to_vec())
        })
        .clone();
    img(image)
        .size(px(18.))
        .flex_none()
        .object_fit(ObjectFit::Contain)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn unit_json_highlighter_classifies_tokens_and_preserves_utf8_boundaries() {
        let p = Palette::read(false).expect("embedded light palette");
        let sample = "{\n  \"name\": \"café \\\"east\\\"\",\n  \"count\": 42,\n  \"enabled\": true,\n  \"empty\": null\n}";
        let spans = highlight_json(sample, p);

        let token = |needle: &str| {
            let start = sample.find(needle).expect("needle present");
            let end = start + needle.len();
            spans
                .iter()
                .find(|(r, _)| *r == (start..end))
                .map(|(_, style)| *style)
                .expect("token highlighted")
        };

        assert_eq!(token("\"name\"").color, Some(p.accent));
        assert_eq!(token("\"café \\\"east\\\"\"").color, Some(p.success));
        assert_eq!(token("42").color, Some(p.warning));
        assert_eq!(token("true").color, Some(p.governance));
        assert_eq!(token("null").color, Some(p.secondary));
        assert_eq!(token("null").font_style, Some(FontStyle::Italic));

        let mut prev_end = 0;
        for (range, _) in &spans {
            assert!(range.start >= prev_end);
            assert!(sample.is_char_boundary(range.start));
            assert!(sample.is_char_boundary(range.end));
            prev_end = range.end;
        }
        assert!(looks_like_json(sample));
        assert!(!looks_like_json(
            "resources | where type =~ 'microsoft.compute'"
        ));
    }
}
