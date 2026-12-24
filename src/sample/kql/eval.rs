//! Runs a pipeline over rows held in memory.

use std::cmp::Ordering;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::{Map, Value};

use super::parse::{Aggregate, Column, Expr, Pipeline, Stage};
use super::{KqlError, Row, Tables};

/// A value while it is being worked out. Only times and spans need more than
/// JSON can say, and only until they are stored in a row.
#[derive(Debug, Clone)]
enum Cell {
    Json(Value),
    Time(DateTime<Utc>),
    Span(TimeDelta),
}

const NULL: Cell = Cell::Json(Value::Null);

impl Cell {
    fn into_json(self) -> Value {
        match self {
            Self::Json(value) => value,
            Self::Time(at) => Value::String(at.to_rfc3339_opts(SecondsFormat::Secs, true)),
            Self::Span(span) => Value::String(span.to_string()),
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Json(value) => text(value),
            other => text(&other.clone().into_json()),
        }
    }

    fn is_null(&self) -> bool {
        matches!(self, Self::Json(Value::Null))
    }

    /// A stored true or false may have become a number: see [`answer`].
    fn is_true(&self) -> bool {
        match self {
            Self::Json(Value::Bool(flag)) => *flag,
            Self::Json(Value::Number(number)) => number.as_i64() == Some(1),
            _ => false,
        }
    }

    fn time(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::Time(at) => Some(*at),
            Self::Json(Value::String(text)) => time(text),
            _ => None,
        }
    }

    fn array(&self) -> Option<&Vec<Value>> {
        match self {
            Self::Json(Value::Array(items)) => Some(items),
            _ => None,
        }
    }
}

impl From<Value> for Cell {
    fn from(value: Value) -> Self {
        Self::Json(value)
    }
}

/// `tostring`: null is the empty string, and a bag or list is compact JSON.
fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .map(|at| at.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .ok()
                .and_then(|day| day.and_hms_opt(0, 0, 0))
                .map(|at| at.and_utc())
        })
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        _ => None,
    }
}

fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|n| n.trunc() as i64)),
        Value::String(text) => text.trim().parse().ok(),
        Value::Bool(flag) => Some(i64::from(*flag)),
        _ => None,
    }
}

pub(super) fn run(pipeline: &Pipeline, tables: &Tables<'_>) -> Result<Vec<Row>, KqlError> {
    let mut rows = tables
        .rows
        .get(&pipeline.table)
        .cloned()
        .unwrap_or_default();
    for stage in &pipeline.stages {
        rows = step(stage, rows, tables)?;
    }
    Ok(rows)
}

fn step(stage: &Stage, rows: Vec<Row>, tables: &Tables<'_>) -> Result<Vec<Row>, KqlError> {
    match stage {
        Stage::Where(condition) => {
            let mut kept = Vec::new();
            for row in rows {
                if eval(condition, &row, tables)?.is_true() {
                    kept.push(row);
                }
            }
            Ok(kept)
        }
        Stage::Project(columns) => rows.iter().map(|row| pick(columns, row, tables)).collect(),
        Stage::Extend(columns) => rows
            .into_iter()
            .map(|mut row| {
                // Every column reads the row as it was before this stage.
                let added = pick(columns, &row, tables)?;
                row.extend(added);
                Ok(row)
            })
            .collect(),
        Stage::Distinct(columns) => {
            let mut seen: Vec<Row> = Vec::new();
            for row in &rows {
                let picked = pick(columns, row, tables)?;
                if !seen.contains(&picked) {
                    seen.push(picked);
                }
            }
            Ok(seen)
        }
        Stage::Order(keys) => {
            let mut keyed = rows
                .into_iter()
                .map(|row| {
                    let values = keys
                        .iter()
                        .map(|(key, _)| eval(key, &row, tables))
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok((values, row))
                })
                .collect::<Result<Vec<_>, KqlError>>()?;
            keyed.sort_by(|(a, _), (b, _)| {
                a.iter()
                    .zip(b)
                    .zip(keys)
                    .map(|((a, b), (_, up))| {
                        let order = sorted(a, b);
                        if *up { order } else { order.reverse() }
                    })
                    .find(|order| order.is_ne())
                    .unwrap_or(Ordering::Equal)
            });
            Ok(keyed.into_iter().map(|(_, row)| row).collect())
        }
        Stage::Expand { column, pairs } => {
            let mut expanded = Vec::new();
            for row in rows {
                let items = match eval(&column.value, &row, tables)?.into_json() {
                    Value::Array(items) => items,
                    Value::Object(bag) => bag
                        .into_iter()
                        .map(|(key, value)| {
                            if *pairs {
                                Value::Array(vec![Value::String(key), value])
                            } else {
                                Value::Object(Map::from_iter([(key, value)]))
                            }
                        })
                        .collect(),
                    // A missing list keeps its row, and an empty one does not.
                    other => vec![other],
                };
                for item in items {
                    let mut row = row.clone();
                    row.insert(column.name.clone(), item);
                    expanded.push(row);
                }
            }
            Ok(expanded)
        }
        Stage::Join {
            keep_unmatched,
            right,
            on,
        } => {
            let empty = keep_unmatched.then(|| text_columns(right));
            Ok(join(rows, &run(right, tables)?, on, empty.as_deref()))
        }
        Stage::Summarize { figures, by } => summarize(&rows, figures, by, tables),
    }
}

fn pick(columns: &[Column], row: &Row, tables: &Tables<'_>) -> Result<Row, KqlError> {
    columns
        .iter()
        .map(|column| {
            let value = eval(&column.value, row, tables)?.into_json();
            Ok((column.name.clone(), answer(&column.value, value)))
        })
        .collect()
}

/// Resource Graph sends a true or false it worked out as 1 or 0, and one it
/// read from a resource as it is. Reports show the difference, so keep it.
fn answer(expr: &Expr, value: Value) -> Value {
    fn worked_out(expr: &Expr) -> bool {
        matches!(expr, Expr::Call(name, arguments) if match name.as_str() {
            "tobool" | "isnull" | "isnotnull" | "isempty" | "isnotempty" => true,
            "coalesce" => arguments.iter().any(worked_out),
            _ => false,
        })
    }
    match value {
        Value::Bool(flag) if worked_out(expr) => Value::from(u8::from(flag)),
        other => other,
    }
}

/// The text columns a pipeline ends with. An unmatched join leaves those empty
/// and everything else null.
fn text_columns(pipeline: &Pipeline) -> Vec<&str> {
    let last = pipeline.stages.iter().rev().find_map(|stage| match stage {
        Stage::Project(columns) => Some(columns),
        _ => None,
    });
    last.into_iter()
        .flatten()
        .filter(|column| {
            matches!(&column.value, Expr::Call(name, _) if name == "tostring" || name == "tolower")
        })
        .map(|column| column.name.as_str())
        .collect()
}

/// Right-hand columns that clash take a `1`, as Kusto names them: a query
/// reads `gatewayId1` to ask whether anything matched. `unmatched` is absent
/// for an inner join, else the text columns a row without a match still gets.
fn join(
    left: Vec<Row>,
    right: &[Row],
    on: &[(String, String)],
    unmatched: Option<&[&str]>,
) -> Vec<Row> {
    let key = |row: &Row, name: &str| text(row.get(name).unwrap_or(&Value::Null));
    let renamed = |row: &Row, name: &str| {
        if row.contains_key(name) {
            format!("{name}1")
        } else {
            name.to_owned()
        }
    };
    let mut joined = Vec::new();
    for row in left {
        let mut matched = false;
        for other in right {
            if on.iter().any(|(l, r)| key(&row, l) != key(other, r)) {
                continue;
            }
            matched = true;
            let mut both = row.clone();
            for (name, value) in other {
                both.insert(renamed(&row, name), value.clone());
            }
            joined.push(both);
        }
        if !matched && let Some(columns) = unmatched {
            let mut alone = row.clone();
            for name in columns {
                alone.insert(renamed(&row, name), Value::String(String::new()));
            }
            joined.push(alone);
        }
    }
    joined
}

fn summarize(
    rows: &[Row],
    figures: &[(String, Aggregate)],
    by: &[Column],
    tables: &Tables<'_>,
) -> Result<Vec<Row>, KqlError> {
    let mut groups: Vec<(Row, Vec<&Row>)> = Vec::new();
    let mut found = std::collections::HashMap::<String, usize>::new();
    for row in rows {
        let key = pick(by, row, tables)?;
        let at = *found
            .entry(Value::Object(key.clone()).to_string())
            .or_insert_with(|| {
                groups.push((key, Vec::new()));
                groups.len() - 1
            });
        groups[at].1.push(row);
    }
    groups
        .into_iter()
        .map(|(mut out, members)| {
            for (name, figure) in figures {
                let value = match figure {
                    Aggregate::Count => Value::from(members.len()),
                    Aggregate::CountIf(condition) => {
                        let mut total = 0_u64;
                        for row in &members {
                            total += u64::from(eval(condition, row, tables)?.is_true());
                        }
                        total.into()
                    }
                    Aggregate::Sum(term) => {
                        let mut total = 0_i64;
                        for row in &members {
                            total += whole(&eval(term, row, tables)?.into_json()).unwrap_or(0);
                        }
                        total.into()
                    }
                };
                out.insert(name.clone(), value);
            }
            Ok(out)
        })
        .collect()
}

fn eval(expr: &Expr, row: &Row, tables: &Tables<'_>) -> Result<Cell, KqlError> {
    Ok(match expr {
        Expr::Literal(value) => value.clone().into(),
        Expr::Span(seconds) => Cell::Span(TimeDelta::seconds(*seconds)),
        Expr::Column(name) => row.get(name).cloned().unwrap_or_default().into(),
        Expr::Member(of, name) => match eval(of, row, tables)? {
            Cell::Json(Value::Object(mut bag)) => bag.remove(name).unwrap_or_default().into(),
            _ => NULL,
        },
        Expr::Index(of, index) => {
            let index = eval(index, row, tables)?.into_json();
            match eval(of, row, tables)? {
                Cell::Json(Value::Object(mut bag)) => {
                    bag.remove(&text(&index)).unwrap_or_default().into()
                }
                Cell::Json(Value::Array(mut items)) => whole(&index)
                    .and_then(|at| usize::try_from(at).ok())
                    .filter(|at| *at < items.len())
                    .map_or(NULL, |at| items.swap_remove(at).into()),
                _ => NULL,
            }
        }
        Expr::And(left, right) => {
            Value::Bool(eval(left, row, tables)?.is_true() && eval(right, row, tables)?.is_true())
                .into()
        }
        Expr::Or(left, right) => {
            Value::Bool(eval(left, row, tables)?.is_true() || eval(right, row, tables)?.is_true())
                .into()
        }
        Expr::In(value, options, ignore_case) => {
            let value = eval(value, row, tables)?;
            let mut found = false;
            for option in options {
                let option = eval(option, row, tables)?;
                found |= if *ignore_case {
                    value.text().eq_ignore_ascii_case(&option.text())
                } else {
                    same(&value, &option)
                };
            }
            Value::Bool(found).into()
        }
        Expr::Binary(mark, left, right) => {
            binary(mark, &eval(left, row, tables)?, &eval(right, row, tables)?)?
        }
        Expr::Call(name, arguments) => {
            let arguments = arguments
                .iter()
                .map(|argument| eval(argument, row, tables))
                .collect::<Result<Vec<_>, _>>()?;
            call(name, &arguments, tables)?
        }
    })
}

/// `==`. A dynamic value compares with a string by its text, and nothing but
/// null equals null, which is what lets `!= true` catch a setting Azure leaves
/// out.
fn same(left: &Cell, right: &Cell) -> bool {
    match (left, right) {
        (Cell::Json(Value::Number(a)), Cell::Json(Value::Number(b))) => a.as_f64() == b.as_f64(),
        (a, b) if a.is_null() || b.is_null() => a.is_null() && b.is_null(),
        (flag @ Cell::Json(Value::Bool(_)), Cell::Json(Value::Number(_)))
        | (Cell::Json(Value::Number(_)), flag @ Cell::Json(Value::Bool(_))) => {
            flag.is_true()
                == (if std::ptr::eq(flag, left) {
                    right
                } else {
                    left
                })
                .is_true()
        }
        (a, b) => a.text() == b.text(),
    }
}

/// Which of two values is larger, or `None` where the question has no answer.
fn compared(left: &Cell, right: &Cell) -> Option<Ordering> {
    match (left, right) {
        (Cell::Time(_), other) | (other, Cell::Time(_)) if other.time().is_some() => {
            left.time()?.partial_cmp(&right.time()?)
        }
        (Cell::Json(a), Cell::Json(b)) => number(a)?.partial_cmp(&number(b)?),
        _ => None,
    }
}

fn sorted(left: &Cell, right: &Cell) -> Ordering {
    if let (Cell::Json(Value::Number(_)), Cell::Json(Value::Number(_))) = (left, right) {
        return compared(left, right).unwrap_or(Ordering::Equal);
    }
    left.text().cmp(&right.text())
}

fn binary(mark: &str, left: &Cell, right: &Cell) -> Result<Cell, KqlError> {
    let folded = |cell: &Cell| cell.text().to_lowercase();
    let answer = match mark {
        "==" => same(left, right),
        "!=" => !same(left, right),
        "=~" => folded(left) == folded(right),
        "!~" => folded(left) != folded(right),
        "<" => compared(left, right).is_some_and(Ordering::is_lt),
        "<=" => compared(left, right).is_some_and(Ordering::is_le),
        ">" => compared(left, right).is_some_and(Ordering::is_gt),
        ">=" => compared(left, right).is_some_and(Ordering::is_ge),
        "contains" => folded(left).contains(&folded(right)),
        "endswith" => folded(left).ends_with(&folded(right)),
        "startswith" => folded(left).starts_with(&folded(right)),
        "regex" => pattern(&right.text())?.is_match(&left.text()),
        _ => return Ok(arithmetic(mark, left, right)),
    };
    Ok(Value::Bool(answer).into())
}

fn arithmetic(mark: &str, left: &Cell, right: &Cell) -> Cell {
    match (left, right) {
        (Cell::Time(at), Cell::Span(span)) if mark == "+" => Cell::Time(*at + *span),
        (Cell::Time(at), Cell::Span(span)) if mark == "-" => Cell::Time(*at - *span),
        (Cell::Json(Value::Number(a)), Cell::Json(Value::Number(b))) => {
            if let (Some(a), Some(b)) = (a.as_i64(), b.as_i64()) {
                let whole = match mark {
                    "+" => a.checked_add(b),
                    "-" => a.checked_sub(b),
                    "*" => a.checked_mul(b),
                    _ => a.checked_div(b),
                };
                return whole.map_or(NULL, |n| Value::from(n).into());
            }
            let (a, b) = (
                a.as_f64().unwrap_or_default(),
                b.as_f64().unwrap_or_default(),
            );
            Value::from(match mark {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                _ => a / b,
            })
            .into()
        }
        _ => NULL,
    }
}

fn pattern(source: &str) -> Result<regex::Regex, KqlError> {
    regex::Regex::new(source).map_err(|err| KqlError::Syntax(err.to_string()))
}

fn call(name: &str, arguments: &[Cell], tables: &Tables<'_>) -> Result<Cell, KqlError> {
    let first = arguments.first().unwrap_or(&NULL);
    let at = |index: usize| arguments.get(index).unwrap_or(&NULL);
    let json = |index: usize| at(index).clone().into_json();
    Ok(match name {
        "tostring" => Value::String(first.text()).into(),
        "tolower" => Value::String(first.text().to_lowercase()).into(),
        // A 32-bit type: a larger number is null, not a wrong number.
        "toint" => whole(&json(0))
            .and_then(|n| i32::try_from(n).ok())
            .map_or(NULL, |n| Value::from(n).into()),
        "tolong" => whole(&json(0)).map_or(NULL, |n| Value::from(n).into()),
        "todouble" => number(&json(0)).map_or(NULL, |n| Value::from(n).into()),
        "tobool" => match first.text().to_lowercase().as_str() {
            "true" | "1" => Value::Bool(true).into(),
            "false" | "0" => Value::Bool(false).into(),
            _ => NULL,
        },
        "todatetime" => first.time().map_or(NULL, Cell::Time),
        "now" => Cell::Time(tables.now),
        "isnull" => Value::Bool(first.is_null()).into(),
        "isnotnull" => Value::Bool(!first.is_null()).into(),
        "isempty" => Value::Bool(first.text().is_empty()).into(),
        "isnotempty" => Value::Bool(!first.text().is_empty()).into(),
        // An empty string counts as missing, so a fallback after it is used.
        "coalesce" => arguments
            .iter()
            .find(|cell| !cell.text().is_empty())
            .cloned()
            .unwrap_or_else(|| arguments.last().cloned().unwrap_or(NULL)),
        "iff" => at(if first.is_true() { 1 } else { 2 }).clone(),
        "array_length" => first
            .array()
            .map_or(NULL, |items| Value::from(items.len()).into()),
        "pack_array" => {
            Value::Array(arguments.iter().cloned().map(Cell::into_json).collect()).into()
        }
        "bag_keys" => match json(0) {
            Value::Object(bag) => {
                Value::Array(bag.into_iter().map(|(key, _)| key.into()).collect()).into()
            }
            _ => NULL,
        },
        "strcat" => Value::String(arguments.iter().map(Cell::text).collect()).into(),
        "strcat_array" => first.array().map_or(NULL, |items| {
            let parts: Vec<_> = items.iter().map(text).collect();
            Value::String(parts.join(&at(1).text())).into()
        }),
        "split" => Value::Array(
            first
                .text()
                .split(&at(1).text())
                .map(|part| part.to_owned().into())
                .collect(),
        )
        .into(),
        "indexof" => first
            .text()
            .find(&at(1).text())
            .map_or(Value::from(-1), Value::from)
            .into(),
        "substring" => {
            let from = whole(&json(1)).map_or(0, |n| usize::try_from(n).unwrap_or(0));
            let length = whole(&json(2)).map_or(0, |n| usize::try_from(n).unwrap_or(0));
            Value::String(first.text().chars().skip(from).take(length).collect()).into()
        }
        "extract" => {
            let group = whole(&json(1)).map_or(0, |n| usize::try_from(n).unwrap_or(0));
            pattern(&first.text())?
                .captures(&at(2).text())
                .and_then(|found| found.get(group))
                .map_or_else(String::new, |found| found.as_str().to_owned())
                .pipe(|found| Value::String(found).into())
        }
        other => return Err(KqlError::Unsupported(format!("the function `{other}`"))),
    })
}

trait Pipe: Sized {
    fn pipe<T>(self, then: impl FnOnce(Self) -> T) -> T {
        then(self)
    }
}
impl Pipe for String {}
