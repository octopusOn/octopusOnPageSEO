//! Filters and order of list reports, asked of Ahrefs so they reach every row it holds.
//!
//! A [`ListQuery`] (the platform's own) names fields by the platform's names (`volume`, `kd`,
//! `position` …); each report has a field list ([`FieldSpec`]) mapping them to Ahrefs columns.
//! [`apply`] writes Ahrefs' `where` (a JSON filter) and `order_by` into the task, in a fixed
//! order, so the same query always makes the same task. Ahrefs lists always start at the first
//! row, so a query with an offset is refused: pages page through the rows already read.

use octopuson_dataforseo::query::{Direction, Filter, ListQuery, Op};
use serde_json::{Map, Value, json};

use crate::{AhrefsError, Column, column};

/// Most filters one task takes (as many as DataForSEO, so a query fits both).
pub const MAX_FILTERS: usize = 8;

/// Most sorting rules one task takes.
pub const MAX_ORDER: usize = 3;

/// What a field holds, which decides the conditions it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A number.
    Number,
    /// US dollars, which Ahrefs holds in cents.
    Cents,
    /// Text.
    Text,
    /// True or false.
    Flag,
    /// The search intent, held by Ahrefs as one flag per intent (`is_commercial` …).
    Intent,
}

/// A field of a report: the platform's name and Ahrefs' column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpec {
    /// The platform's name (`volume`).
    pub name: &'static str,
    /// Ahrefs' column and its units a row.
    pub column: Column,
    /// What it holds.
    pub kind: Kind,
}

const fn field(name: &'static str, column: Column, kind: Kind) -> FieldSpec {
    FieldSpec { name, column, kind }
}

/// Intents a keyword can have, as the platform names them, with Ahrefs' flag.
pub(crate) const INTENTS: &[(&str, &str)] = &[
    ("navigational", "is_navigational"),
    ("transactional", "is_transactional"),
    ("commercial", "is_commercial"),
    ("informational", "is_informational"),
];

fn invalid(message: String) -> AhrefsError {
    AhrefsError::Config(message)
}

fn spec_of<'f>(name: &str, fields: &'f [FieldSpec]) -> Result<&'f FieldSpec, AhrefsError> {
    fields
        .iter()
        .find(|spec| spec.name == name)
        .ok_or_else(|| invalid(format!("filters: `{name}` cannot be asked of Ahrefs")))
}

fn condition(column: &str, word: &str, value: Value) -> Value {
    let mut condition = Map::new();
    condition.insert("field".to_owned(), json!(column));
    condition.insert("is".to_owned(), Value::Array(vec![json!(word), value]));
    Value::Object(condition)
}

fn negate(filter: Value) -> Value {
    let mut negated = Map::new();
    negated.insert("not".to_owned(), filter);
    Value::Object(negated)
}

fn number_word(op: Op) -> Option<&'static str> {
    Some(match op {
        Op::Eq => "eq",
        Op::Ne => "neq",
        Op::Lt => "lt",
        Op::Le => "lte",
        Op::Gt => "gt",
        Op::Ge => "gte",
        _ => return None,
    })
}

/// A filter as Ahrefs takes it, checked against its field.
fn filter_of(filter: &Filter, fields: &[FieldSpec]) -> Result<Value, AhrefsError> {
    let spec = spec_of(&filter.field, fields)?;
    let column = spec.column.name;
    let refused = || {
        invalid(format!(
            "filters: `{}` does not take this condition on Ahrefs",
            filter.field
        ))
    };
    let text = filter
        .value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    match spec.kind {
        Kind::Number | Kind::Cents => {
            let word = number_word(filter.op).ok_or_else(refused)?;
            let number = filter.value.as_f64().ok_or_else(refused)?;
            let value = if spec.kind == Kind::Cents {
                json!((number * 100.0).round())
            } else {
                filter.value.clone()
            };
            Ok(condition(column, word, value))
        }
        Kind::Flag => match (filter.op, &filter.value) {
            (Op::Eq, Value::Bool(_)) => Ok(condition(column, "eq", filter.value.clone())),
            _ => Err(refused()),
        },
        Kind::Intent => {
            let wanted = text.ok_or_else(refused)?.to_lowercase();
            let (_, flag) = INTENTS
                .iter()
                .find(|(name, _)| *name == wanted)
                .ok_or_else(refused)?;
            match filter.op {
                Op::Eq => Ok(condition(flag, "eq", json!(true))),
                Op::Ne => Ok(condition(flag, "eq", json!(false))),
                _ => Err(refused()),
            }
        }
        Kind::Text => match filter.op {
            Op::Eq => Ok(condition(column, "eq", json!(text.ok_or_else(refused)?))),
            Op::Ne => Ok(condition(column, "neq", json!(text.ok_or_else(refused)?))),
            Op::Contains => Ok(condition(
                column,
                "isubstring",
                json!(text.ok_or_else(refused)?),
            )),
            Op::NotContains => Ok(negate(condition(
                column,
                "isubstring",
                json!(text.ok_or_else(refused)?),
            ))),
            Op::StartsWith => Ok(condition(
                column,
                "prefix",
                json!(text.ok_or_else(refused)?),
            )),
            Op::In | Op::NotIn => {
                let items = filter.value.as_array().ok_or_else(refused)?;
                let mut any = Vec::with_capacity(items.len());
                for item in items {
                    let item = item
                        .as_str()
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .ok_or_else(refused)?;
                    any.push(condition(column, "eq", json!(item)));
                }
                if any.is_empty() {
                    return Err(refused());
                }
                let either = json!({ "or": any });
                Ok(if filter.op == Op::NotIn {
                    negate(either)
                } else {
                    either
                })
            }
            _ => Err(refused()),
        },
    }
}

/// Writes `query` into `task`: its filters beside the task's own `where` (all of which must
/// hold), and its order in place of the report's.
///
/// # Errors
/// [`AhrefsError::Config`] for a field Ahrefs is not asked about, a condition it does not take,
/// a value of the wrong kind, too many filters or sorting rules, or an offset.
pub fn apply(task: &mut Value, query: &ListQuery, fields: &[FieldSpec]) -> Result<(), AhrefsError> {
    if query.is_empty() {
        return Ok(());
    }
    if query.offset > 0 {
        return Err(invalid(
            "Ahrefs lists start at the first row: ask for more rows instead".to_owned(),
        ));
    }
    if query.filters.len() > MAX_FILTERS {
        return Err(invalid(format!("filters: at most {MAX_FILTERS}")));
    }
    let mut filters: Vec<Value> = Vec::new();
    for filter in &query.filters {
        filters.push(filter_of(filter, fields)?);
    }
    // The same filters in any order make the same task.
    filters.sort_by_key(Value::to_string);
    filters.dedup();
    if !filters.is_empty() {
        let mut joined: Vec<Value> = Vec::new();
        if let Some(own) = task.get("where").filter(|own| !own.is_null()).cloned() {
            joined.push(own);
        }
        joined.extend(filters);
        task["where"] = if joined.len() == 1 {
            joined.remove(0)
        } else {
            json!({ "and": joined })
        };
    }
    if !query.order.is_empty() {
        if query.order.len() > MAX_ORDER {
            return Err(invalid(format!("order: at most {MAX_ORDER} rules")));
        }
        let mut rules = Vec::with_capacity(query.order.len());
        for rule in &query.order {
            let spec = spec_of(&rule.field, fields)
                .ok()
                .filter(|spec| spec.kind != Kind::Intent)
                .ok_or_else(|| invalid(format!("order: cannot sort by `{}`", rule.field)))?;
            let direction = match rule.direction {
                Direction::Asc => "asc",
                Direction::Desc => "desc",
            };
            rules.push(format!("{}:{direction}", spec.column.name));
        }
        task["order_by"] = json!(rules.join(","));
    }
    Ok(())
}

/// The columns `query` filters or sorts by, which Ahrefs counts in each row's units.
pub fn columns_of(query: &ListQuery, fields: &[FieldSpec]) -> Vec<Column> {
    let names = query
        .filters
        .iter()
        .map(|filter| filter.field.as_str())
        .chain(query.order.iter().map(|rule| rule.field.as_str()));
    let mut columns = Vec::new();
    for name in names {
        let Some(spec) = fields.iter().find(|spec| spec.name == name) else {
            continue;
        };
        if spec.kind == Kind::Intent {
            columns.extend(INTENTS.iter().map(|(_, flag)| column(flag, 1)));
        } else {
            columns.push(spec.column);
        }
    }
    columns
}

/// Fields of a domain's organic keywords (`site-explorer/organic-keywords`).
pub const ORGANIC_KEYWORD_FIELDS: &[FieldSpec] = &[
    field("keyword", column("keyword", 1), Kind::Text),
    field("volume", column("volume", 10), Kind::Number),
    field("cpc", column("cpc", 1), Kind::Cents),
    field("kd", column("keyword_difficulty", 10), Kind::Number),
    field("intent", column("is_informational", 1), Kind::Intent),
    field("position", column("best_position", 1), Kind::Number),
    field("previous", column("best_position_prev", 1), Kind::Number),
    field("traffic", column("sum_traffic", 10), Kind::Number),
    field("url", column("best_position_url", 1), Kind::Text),
    field("words", column("words", 1), Kind::Number),
];

/// Fields of Keywords Explorer lists (`matching-terms`, `related-terms`).
pub const KEYWORD_FIELDS: &[FieldSpec] = &[
    field("keyword", column("keyword", 1), Kind::Text),
    field("volume", column("volume", 10), Kind::Number),
    field("cpc", column("cpc", 1), Kind::Cents),
    field("kd", column("difficulty", 10), Kind::Number),
];

/// Fields of a target's backlinks (`site-explorer/all-backlinks`).
pub const BACKLINK_FIELDS: &[FieldSpec] = &[
    field("domain", column("name_source", 1), Kind::Text),
    field("url", column("url_from", 1), Kind::Text),
    field("target", column("url_to", 1), Kind::Text),
    field("anchor", column("anchor", 1), Kind::Text),
    field("dofollow", column("is_dofollow", 1), Kind::Flag),
    field("rank", column("url_rating_source", 1), Kind::Number),
    field(
        "domain_rank",
        column("domain_rating_source", 1),
        Kind::Number,
    ),
];

/// Fields of a target's referring domains (`site-explorer/refdomains`).
pub const REFERRING_DOMAIN_FIELDS: &[FieldSpec] = &[
    field("domain", column("domain", 1), Kind::Text),
    field("rank", column("domain_rating", 1), Kind::Number),
    field("backlinks", column("links_to_target", 1), Kind::Number),
];
