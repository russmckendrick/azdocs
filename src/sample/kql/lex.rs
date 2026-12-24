//! Text to tokens. Comments and whitespace go; everything else the query pack
//! writes becomes one of these.

use super::KqlError;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Token {
    Ident(String),
    Text(String),
    Int(i64),
    Real(f64),
    /// A literal such as `90d`, in seconds.
    Span(i64),
    /// An operator or a piece of punctuation.
    Mark(&'static str),
}

/// Longest first, so `=~` is never read as `=` followed by `~`.
const MARKS: &[&str] = &[
    "==", "=~", "!=", "!~", "<=", ">=", "|", "(", ")", "[", "]", "{", "}", ",", ".", "=", "<", ">",
    "+", "-", "*", "/", ":", "~", "$", "!",
];

pub(super) fn tokens(source: &str) -> Result<Vec<Token>, KqlError> {
    let mut found = Vec::new();
    let mut rest = source;
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else {
            return Ok(found);
        };
        if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
            continue;
        }
        let used = if first == '@' && rest[1..].starts_with(['"', '\'']) {
            let (text, used) = quoted(&rest[1..], true)?;
            found.push(Token::Text(text));
            used + 1
        } else if first == '"' || first == '\'' {
            let (text, used) = quoted(rest, false)?;
            found.push(Token::Text(text));
            used
        } else if first.is_ascii_digit() {
            let (token, used) = number(rest)?;
            found.push(token);
            used
        } else if first.is_ascii_alphabetic() || first == '_' {
            let used = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            found.push(Token::Ident(rest[..used].to_owned()));
            used
        } else {
            let mark = MARKS
                .iter()
                .find(|mark| rest.starts_with(**mark))
                .ok_or_else(|| KqlError::Syntax(format!("unexpected character `{first}`")))?;
            found.push(Token::Mark(mark));
            mark.len()
        };
        rest = &rest[used..];
    }
}

/// The text of a quoted string and how many bytes it took. A verbatim string
/// (`@'...'`) keeps its backslashes, which is why regular expressions use one.
fn quoted(source: &str, verbatim: bool) -> Result<(String, usize), KqlError> {
    let mut chars = source.char_indices();
    let quote = chars.next().map_or('"', |(_, c)| c);
    let mut text = String::new();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' if !verbatim => match chars.next() {
                Some((_, 'n')) => text.push('\n'),
                Some((_, 't')) => text.push('\t'),
                Some((_, other)) => text.push(other),
                None => break,
            },
            c if c == quote => return Ok((text, at + c.len_utf8())),
            c => text.push(c),
        }
    }
    Err(KqlError::Syntax("a string is never closed".to_owned()))
}

fn number(source: &str) -> Result<(Token, usize), KqlError> {
    let digits = source
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(source.len());
    let after = &source[digits..];
    let bad = || KqlError::Syntax(format!("`{}` is not a number", &source[..digits]));
    if let Some(fraction) = after.strip_prefix('.')
        && fraction.starts_with(|c: char| c.is_ascii_digit())
    {
        let more = fraction
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(fraction.len());
        let used = digits + 1 + more;
        return Ok((
            Token::Real(source[..used].parse().map_err(|_| bad())?),
            used,
        ));
    }
    let whole: i64 = source[..digits].parse().map_err(|_| bad())?;
    let unit = after
        .find(|c: char| !c.is_ascii_alphabetic())
        .map_or(after, |end| &after[..end]);
    let seconds = match unit {
        "" => return Ok((Token::Int(whole), digits)),
        "d" => 86_400,
        "h" => 3_600,
        "m" => 60,
        "s" => 1,
        other => {
            return Err(KqlError::Unsupported(format!("the time unit `{other}`")));
        }
    };
    Ok((Token::Span(whole * seconds), digits + unit.len()))
}
