//! Colours for the three languages, a line at a time. Enough to read by, not a
//! parser: a string that runs over lines is coloured as code after the first.
use super::*;

/// The coloured parts of a line, in order.
pub(super) fn highlight_line(
    format: IacFormat,
    line: &str,
    p: crate::theme::Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    match format {
        IacFormat::Bicep | IacFormat::All => highlight_bicep_line(line, p),
        IacFormat::Terraform => highlight_hcl_line(line, p),
        IacFormat::Azcli => highlight_bash_line(line, p),
    }
}

fn style_comment(comment: &str, p: crate::theme::Palette) -> HighlightStyle {
    let is_todo = comment.contains("TODO");
    HighlightStyle {
        color: Some(if is_todo { p.warning_text } else { p.secondary }),
        font_style: Some(FontStyle::Italic),
        font_weight: is_todo.then_some(FontWeight::MEDIUM),
        ..Default::default()
    }
}

fn style_keyword(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.governance),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    }
}

fn style_string(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.success_text),
        ..Default::default()
    }
}

fn style_key(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.accent),
        ..Default::default()
    }
}

fn style_number(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.warning_text),
        ..Default::default()
    }
}

fn style_punct(p: crate::theme::Palette) -> HighlightStyle {
    HighlightStyle {
        color: Some(p.secondary),
        ..Default::default()
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn scan_quoted(line: &str, start: usize, quote: u8) -> usize {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        if bytes[i] == b'\\' && quote == b'"' {
            i += 1;
            if i < len {
                i += line[i..].chars().next().map_or(1, char::len_utf8);
            }
        } else if bytes[i] == quote {
            i += 1;
            break;
        } else {
            i += 1;
        }
    }
    i
}

fn highlight_bicep_line(
    line: &str,
    p: crate::theme::Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    const KEYWORDS: &[&str] = &[
        "targetScope",
        "param",
        "var",
        "resource",
        "module",
        "output",
        "existing",
        "using",
        "true",
        "false",
        "null",
        "for",
        "in",
        "if",
    ];
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            out.push((i..len, style_comment(&line[i..], p)));
            break;
        } else if b == b'\'' {
            let end = scan_quoted(line, i, b'\'');
            out.push((i..end, style_string(p)));
            i = end;
        } else if b == b'@' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((start..i, style_number(p)));
        } else if matches!(b, b'{' | b'}' | b'[' | b']' | b':' | b'=' | b',') {
            out.push((i..i + 1, style_punct(p)));
            i += 1;
        } else if b.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            out.push((start..i, style_number(p)));
        } else if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let mut peek = i;
            while peek < len && bytes[peek].is_ascii_whitespace() {
                peek += 1;
            }
            if KEYWORDS.contains(&word) {
                out.push((start..i, style_keyword(p)));
            } else if peek < len && bytes[peek] == b':' {
                out.push((start..i, style_key(p)));
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

fn highlight_hcl_line(line: &str, p: crate::theme::Palette) -> Vec<(Range<usize>, HighlightStyle)> {
    const KEYWORDS: &[&str] = &[
        "terraform",
        "required_providers",
        "required_version",
        "provider",
        "resource",
        "variable",
        "locals",
        "output",
        "import",
        "data",
        "module",
        "true",
        "false",
        "null",
    ];
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'#' || (b == b'/' && i + 1 < len && bytes[i + 1] == b'/') {
            out.push((i..len, style_comment(&line[i..], p)));
            break;
        } else if b == b'"' {
            let end = scan_quoted(line, i, b'"');
            out.push((i..end, style_string(p)));
            i = end;
        } else if matches!(b, b'{' | b'}' | b'[' | b']' | b'=' | b',') {
            out.push((i..i + 1, style_punct(p)));
            i += 1;
        } else if b.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            out.push((start..i, style_number(p)));
        } else if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &line[start..i];
            let mut peek = i;
            while peek < len && bytes[peek].is_ascii_whitespace() {
                peek += 1;
            }
            if KEYWORDS.contains(&word) {
                out.push((start..i, style_keyword(p)));
            } else if peek < len && bytes[peek] == b'=' && bytes.get(peek + 1) != Some(&b'=') {
                out.push((start..i, style_key(p)));
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

fn highlight_bash_line(
    line: &str,
    p: crate::theme::Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    const KEYWORDS: &[&str] = &["az", "set", "export", "source", "echo", "if", "then", "fi"];
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            out.push((i..len, style_comment(&line[i..], p)));
            break;
        } else if b == b'\'' || b == b'"' {
            let end = scan_quoted(line, i, b);
            out.push((i..end, style_string(p)));
            i = end;
        } else if b == b'$' {
            let start = i;
            i += 1;
            if i < len && bytes[i] == b'{' {
                while i < len && bytes[i] != b'}' {
                    i += 1;
                }
                if i < len {
                    i += 1;
                }
            } else {
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            out.push((start..i, style_number(p)));
        } else if b == b'\\' && i + 1 == len {
            out.push((i..len, style_punct(p)));
            break;
        } else if b == b'-' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let start = i;
            while i < len && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((start..i, style_key(p)));
        } else if is_ident_start(b) && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let start = i;
            i += 1;
            while i < len && is_ident_char(bytes[i]) {
                i += 1;
            }
            if KEYWORDS.contains(&&line[start..i]) {
                out.push((start..i, style_keyword(p)));
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn unit_iac_highlighters_classify_bicep_hcl_and_bash_tokens() {
        let p = crate::theme::Palette::read(true).expect("embedded dark palette");

        let bicep = "resource vnet 'Microsoft.Network/virtualNetworks@2024-01-01' = { // net";
        let b_spans = highlight_bicep_line(bicep, p);
        assert!(
            b_spans
                .iter()
                .any(|(r, s)| &bicep[r.clone()] == "resource" && s.color == Some(p.governance))
        );
        assert!(b_spans.iter().any(|(r, s)| &bicep[r.clone()]
            == "'Microsoft.Network/virtualNetworks@2024-01-01'"
            && s.color == Some(p.success_text)));
        assert!(
            b_spans
                .iter()
                .any(|(r, s)| &bicep[r.clone()] == "// net" && s.color == Some(p.secondary))
        );

        let todo = "  // TODO: supply admin password";
        let t_spans = highlight_bicep_line(todo, p);
        assert!(t_spans.iter().any(
            |(r, s)| &todo[r.clone()] == "// TODO: supply admin password"
                && s.color == Some(p.warning_text)
        ));

        let hcl = "  location = \"uksouth\" # region";
        let h_spans = highlight_hcl_line(hcl, p);
        assert!(
            h_spans
                .iter()
                .any(|(r, s)| &hcl[r.clone()] == "location" && s.color == Some(p.accent))
        );
        assert!(
            h_spans
                .iter()
                .any(|(r, s)| &hcl[r.clone()] == "\"uksouth\"" && s.color == Some(p.success_text))
        );
        assert!(
            h_spans
                .iter()
                .any(|(r, s)| &hcl[r.clone()] == "# region" && s.color == Some(p.secondary))
        );

        let bash = "az group create --name 'rg-app' --location $LOC";
        let s_spans = highlight_bash_line(bash, p);
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "az" && s.color == Some(p.governance))
        );
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "--name" && s.color == Some(p.accent))
        );
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "'rg-app'" && s.color == Some(p.success_text))
        );
        assert!(
            s_spans
                .iter()
                .any(|(r, s)| &bash[r.clone()] == "$LOC" && s.color == Some(p.warning_text))
        );
    }
}
