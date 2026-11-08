//! Filters, order and paging of list reports, asked of Semrush so they reach every line it
//! holds.
//!
//! A [`ListQuery`] (the platform's own) names fields by the platform's names; each report has a
//! field list ([`FieldSpec`]) mapping them to Semrush's column codes. [`apply`] writes
//! `display_filter` (`+|Nq|Gt|100|-|Ph|Co|brand`), `display_sort` (one rule) and
//! `display_offset` into the task, in a fixed order, so the same query always makes the same
//! task. Semrush compares numbers with `Eq`, `Gt` and `Lt` only; "at least" and "at most" are
//! asked as "not less" and "not more".

use octopuson_dataforseo::query::{Direction, Filter, ListQuery, Op};
use serde_json::{Value, json};

use crate::SemrushError;

/// Most filters one task takes.
pub const MAX_FILTERS: usize = 25;

/// Farthest line a list can start at.
pub const MAX_OFFSET: u32 = 100_000;

/// What a field holds, which decides the conditions it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A number.
    Number,
    /// Text.
    Text,
    /// The search intent (`0`–`3`).
    Intent,
    /// A backlink kind filter (`type`): true asks follow links, false nofollow ones.
    Follow,
    /// Text a backlink filter matches (`anchor`, `refdomain`).
    LinkText,
    /// A number lists sort by but Semrush does not filter by.
    Sorted,
}

/// A field of a report: the platform's name and Semrush's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpec {
    /// The platform's name (`volume`).
    pub name: &'static str,
    /// Semrush's column code (`Nq`).
    pub code: &'static str,
    /// What it holds.
    pub kind: Kind,
    /// Whether lists sort by it (`nq_desc`).
    pub sorts: bool,
}

const fn field(name: &'static str, code: &'static str, kind: Kind, sorts: bool) -> FieldSpec {
    FieldSpec {
        name,
        code,
        kind,
        sorts,
    }
}

fn invalid(message: String) -> SemrushError {
    SemrushError::Config(message)
}

/// The code of an intent as the platform names it.
fn intent_code(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "commercial" => "0",
        "informational" => "1",
        "navigational" => "2",
        "transactional" => "3",
        _ => return None,
    })
}

/// A number as a filter writes it.
fn number_text(value: &Value) -> Option<String> {
    let number = value.as_f64()?;
    Some(if number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{number:.0}")
    } else {
        number.to_string()
    })
}

/// A filter as Semrush takes it (`sign|field|operation|value`), checked against its field.
fn filter_of(filter: &Filter, fields: &[FieldSpec]) -> Result<String, SemrushError> {
    let spec = fields
        .iter()
        .find(|spec| spec.name == filter.field)
        .ok_or_else(|| {
            invalid(format!(
                "filters: `{}` cannot be asked of Semrush",
                filter.field
            ))
        })?;
    let refused = || {
        invalid(format!(
            "filters: `{}` does not take this condition on Semrush",
            filter.field
        ))
    };
    let text = filter
        .value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty() && !text.contains('|'));
    let code = spec.code;
    let (sign, operation, value) = match spec.kind {
        Kind::Number => {
            let value = number_text(&filter.value).ok_or_else(refused)?;
            match filter.op {
                Op::Eq => ("+", "Eq", value),
                Op::Ne => ("-", "Eq", value),
                Op::Gt => ("+", "Gt", value),
                Op::Lt => ("+", "Lt", value),
                Op::Ge => ("-", "Lt", value),
                Op::Le => ("-", "Gt", value),
                _ => return Err(refused()),
            }
        }
        Kind::Text => {
            let value = text.ok_or_else(refused)?.to_owned();
            match filter.op {
                Op::Eq => ("+", "Eq", value),
                Op::Ne => ("-", "Eq", value),
                Op::Contains => ("+", "Co", value),
                Op::NotContains => ("-", "Co", value),
                Op::StartsWith => ("+", "Bw", value),
                _ => return Err(refused()),
            }
        }
        Kind::Intent => {
            let value = intent_code(text.ok_or_else(refused)?).ok_or_else(refused)?;
            match filter.op {
                Op::Eq => ("+", "Eq", value.to_owned()),
                Op::Ne => ("-", "Eq", value.to_owned()),
                _ => return Err(refused()),
            }
        }
        Kind::Follow => match (filter.op, &filter.value) {
            (Op::Eq, Value::Bool(follow)) => (
                "+",
                "",
                if *follow { "follow" } else { "nofollow" }.to_owned(),
            ),
            _ => return Err(refused()),
        },
        Kind::LinkText => match filter.op {
            Op::Contains | Op::Eq => ("+", "", text.ok_or_else(refused)?.to_owned()),
            Op::NotContains | Op::Ne => ("-", "", text.ok_or_else(refused)?.to_owned()),
            _ => return Err(refused()),
        },
        Kind::Sorted => return Err(refused()),
    };
    Ok(format!("{sign}|{code}|{operation}|{value}"))
}

/// Writes `query` into `task`: its filters beside the task's own `display_filter` (all of which
/// must hold), its first sorting rule in place of the report's, and its offset (the limit grows
/// by it, as Semrush counts the limit from the first line).
///
/// # Errors
/// [`SemrushError::Config`] for a field Semrush is not asked about, a condition it does not
/// take, a value of the wrong kind, too many filters, more than one sorting rule or an offset
/// too far.
pub fn apply(
    task: &mut Value,
    query: &ListQuery,
    fields: &[FieldSpec],
) -> Result<(), SemrushError> {
    if query.is_empty() {
        return Ok(());
    }
    let mut filters: Vec<String> = Vec::new();
    for filter in &query.filters {
        filters.push(filter_of(filter, fields)?);
    }
    // The same filters in any order make the same task.
    filters.sort();
    filters.dedup();
    if !filters.is_empty() {
        let mut joined: Vec<String> = Vec::new();
        if let Some(own) = task
            .get("display_filter")
            .and_then(Value::as_str)
            .filter(|own| !own.is_empty())
        {
            joined.push(own.to_owned());
        }
        let count = joined.len() + filters.len();
        if count > MAX_FILTERS {
            return Err(invalid(format!("filters: at most {MAX_FILTERS}")));
        }
        joined.extend(filters);
        task["display_filter"] = json!(joined.join("|"));
    }
    match query.order.as_slice() {
        [] => {}
        [rule] => {
            let spec = fields
                .iter()
                .find(|spec| spec.name == rule.field && spec.sorts)
                .ok_or_else(|| invalid(format!("order: cannot sort by `{}`", rule.field)))?;
            let direction = match rule.direction {
                Direction::Asc => "asc",
                Direction::Desc => "desc",
            };
            task["display_sort"] = json!(format!("{}_{direction}", spec.code.to_ascii_lowercase()));
        }
        _ => return Err(invalid("order: Semrush sorts by one rule".to_owned())),
    }
    if query.offset > 0 {
        if query.offset > MAX_OFFSET {
            return Err(invalid(format!("offset: at most {MAX_OFFSET}")));
        }
        let limit = task
            .get("display_limit")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        task["display_offset"] = json!(query.offset);
        task["display_limit"] = json!(limit + u64::from(query.offset));
    }
    Ok(())
}

/// Lines a task is charged for at most: its limit less its offset, or one a keyword for a batch
/// overview.
pub fn lines_asked(task: &Value) -> u64 {
    let phrases = task
        .get("phrase")
        .and_then(Value::as_str)
        .map_or(1, |phrase| phrase.split(';').count() as u64);
    let limit = task
        .get("display_limit")
        .and_then(Value::as_u64)
        .unwrap_or(phrases);
    let offset = task
        .get("display_offset")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    limit.saturating_sub(offset).max(1)
}

/// Fields of a domain's keywords (`domain_organic`, `domain_adwords`).
pub const DOMAIN_KEYWORD_FIELDS: &[FieldSpec] = &[
    field("keyword", "Ph", Kind::Text, false),
    field("volume", "Nq", Kind::Number, true),
    field("cpc", "Cp", Kind::Number, true),
    field("competition", "Co", Kind::Number, true),
    field("kd", "Kd", Kind::Number, true),
    field("intent", "In", Kind::Intent, false),
    field("position", "Po", Kind::Number, true),
    field("previous", "Pp", Kind::Number, false),
    field("traffic", "Tg", Kind::Number, true),
    field("url", "Ur", Kind::Text, false),
];

/// Fields of keyword lists (`phrase_fullsearch`, `phrase_related`, `phrase_questions`).
pub const KEYWORD_FIELDS: &[FieldSpec] = &[
    field("keyword", "Ph", Kind::Text, false),
    field("volume", "Nq", Kind::Number, true),
    field("cpc", "Cp", Kind::Number, true),
    field("competition", "Co", Kind::Number, true),
    field("kd", "Kd", Kind::Number, true),
    field("words", "Wc", Kind::Number, false),
];

/// Fields of a target's backlinks (`backlinks`).
pub const BACKLINK_FIELDS: &[FieldSpec] = &[
    field("dofollow", "type", Kind::Follow, false),
    field("anchor", "anchor", Kind::LinkText, false),
    field("domain", "refdomain", Kind::LinkText, false),
    field("rank", "page_ascore", Kind::Sorted, true),
];

/// Fields of a target's referring domains (`backlinks_refdomains`): sorting only.
pub const REFERRING_DOMAIN_FIELDS: &[FieldSpec] = &[
    field("rank", "domain_ascore", Kind::Sorted, true),
    field("backlinks", "backlinks_num", Kind::Sorted, true),
];
