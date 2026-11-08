//! Keywords Explorer and SERP Overview from Ahrefs: the numbers of given keywords, keywords
//! matching a seed, related keywords and a keyword's result page, read into the platform's
//! report types.

use octopuson_dataforseo::Market;
use octopuson_dataforseo::keywords::{KeywordData, KeywordList, Pattern};
use octopuson_dataforseo::serp::{SerpItem, SerpPage};
use serde_json::{Value, json};

use crate::site::{feature_name, features, intents_of};
use crate::{AhrefsError, Report, column, dollars, rows, small, text, whole};

/// Columns of every Keywords Explorer list.
const KEYWORD_COLUMNS: &[crate::Column] = &[
    column("keyword", 1),
    column("volume", 10),
    column("cpc", 1),
    column("difficulty", 10),
    column("intents", 10),
    column("serp_features", 1),
];

/// The numbers of given keywords.
pub const OVERVIEW: Report = Report {
    endpoint: "keywords-explorer/overview",
    columns: KEYWORD_COLUMNS,
};

/// Keywords containing a seed's words or phrase, or questions with them.
pub const MATCHING_TERMS: Report = Report {
    endpoint: "keywords-explorer/matching-terms",
    columns: KEYWORD_COLUMNS,
};

/// Keywords the pages ranking for a seed also rank for or talk about.
pub const RELATED_TERMS: Report = Report {
    endpoint: "keywords-explorer/related-terms",
    columns: KEYWORD_COLUMNS,
};

/// The results of a keyword.
pub const SERP: Report = Report {
    endpoint: "serp-overview/serp-overview",
    columns: &[
        column("position", 1),
        column("type", 1),
        column("url", 1),
        column("title", 1),
    ],
};

/// Most keywords one overview measures.
pub const MAX_OVERVIEW: usize = 1_000;

/// Which keywords a matching-terms list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matching {
    /// Keywords holding every word of the seed, in any order (ideas).
    Terms,
    /// Keywords holding the seed as a phrase (suggestions).
    Phrase,
    /// Questions holding the seed's words.
    Questions,
}

fn cleaned(keywords: &[String]) -> Result<Vec<String>, AhrefsError> {
    let mut kept: Vec<String> = Vec::new();
    for keyword in keywords {
        let keyword = keyword.trim().to_lowercase();
        // Ahrefs separates keywords with commas.
        if !keyword.is_empty() && !keyword.contains(',') && !kept.contains(&keyword) {
            kept.push(keyword);
        }
    }
    if kept.is_empty() {
        return Err(AhrefsError::Config("no keyword given".to_owned()));
    }
    Ok(kept)
}

/// The task of the numbers of `keywords` (up to [`MAX_OVERVIEW`]).
///
/// # Errors
/// [`AhrefsError::Config`] without keywords or with too many.
pub fn overview_task(keywords: &[String], market: &Market) -> Result<Value, AhrefsError> {
    let keywords = cleaned(keywords)?;
    if keywords.len() > MAX_OVERVIEW {
        return Err(AhrefsError::Config(format!(
            "at most {MAX_OVERVIEW} keywords at once"
        )));
    }
    Ok(json!({
        "keywords": keywords.join(","),
        "country": market.country,
        "select": OVERVIEW.select(),
        "limit": keywords.len(),
    }))
}

/// The task of keywords matching `seed`, most searched first.
///
/// # Errors
/// [`AhrefsError::Config`] without a seed.
pub fn matching_task(
    seed: &str,
    market: &Market,
    matching: Matching,
    limit: u32,
) -> Result<Value, AhrefsError> {
    let seed = cleaned(&[seed.to_owned()])?.remove(0);
    let (terms, mode) = match matching {
        Matching::Terms => ("all", "terms"),
        Matching::Phrase => ("all", "phrase"),
        Matching::Questions => ("questions", "terms"),
    };
    Ok(json!({
        "keywords": seed,
        "country": market.country,
        "terms": terms,
        "match_mode": mode,
        "select": MATCHING_TERMS.select(),
        "limit": crate::row_limit(limit),
        "order_by": "volume:desc",
    }))
}

/// The conditions of a pattern on the `keyword` column: its first words as a prefix and its
/// last as a suffix unless a star stands there, the others anywhere.
fn pattern_conditions(pattern: &Pattern) -> Vec<Value> {
    let last = pattern.parts.len().saturating_sub(1);
    pattern
        .parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let word = if index == 0 && !pattern.open_start {
                "prefix"
            } else if index == last && !pattern.open_end {
                "suffix"
            } else {
                "substring"
            };
            json!({ "field": "keyword", "is": [word, part] })
        })
        .collect()
}

/// The task of keywords matching `pattern` (`best * for dogs`): those holding its longest run of
/// words, with its words in place, most searched first.
///
/// # Errors
/// [`AhrefsError::Config`] for a seed that cannot be asked.
pub fn pattern_task(pattern: &Pattern, market: &Market, limit: u32) -> Result<Value, AhrefsError> {
    let mut task = matching_task(pattern.seed(), market, Matching::Phrase, limit)?;
    let mut conditions = pattern_conditions(pattern);
    task["where"] = if conditions.len() == 1 {
        conditions.remove(0)
    } else {
        json!({ "and": conditions })
    };
    Ok(task)
}

/// The task of keywords related to `seed` (what the top ten pages also rank for or talk about),
/// most searched first.
///
/// # Errors
/// [`AhrefsError::Config`] without a seed.
pub fn related_task(seed: &str, market: &Market, limit: u32) -> Result<Value, AhrefsError> {
    let seed = cleaned(&[seed.to_owned()])?.remove(0);
    Ok(json!({
        "keywords": seed,
        "country": market.country,
        "terms": "all",
        "view_for": "top_10",
        "select": RELATED_TERMS.select(),
        "limit": crate::row_limit(limit),
        "order_by": "volume:desc",
    }))
}

/// A keyword from a Keywords Explorer row.
pub fn keyword_data(row: &Value) -> Option<KeywordData> {
    let keyword = text(row, "keyword")?;
    let intents = row.get("intents").unwrap_or(&Value::Null);
    let (intent, other_intents) = intents_of(|flag| {
        intents
            .get(flag.trim_start_matches("is_"))
            .and_then(Value::as_bool)
            == Some(true)
    });
    Some(KeywordData {
        keyword,
        volume: whole(row, "volume"),
        cpc: dollars(row, "cpc"),
        difficulty: small(row, "difficulty"),
        intent,
        other_intents,
        serp_features: features(row, "serp_features"),
        ..KeywordData::default()
    })
}

/// Reads a Keywords Explorer answer; Ahrefs does not count every row, so `total` is the rows
/// read.
pub fn keyword_list_from_result(result: &[Value]) -> KeywordList {
    let keywords: Vec<KeywordData> = rows(result, "keywords")
        .iter()
        .filter_map(keyword_data)
        .collect();
    KeywordList {
        total: keywords.len() as u64,
        seed: None,
        keywords,
    }
}

/// The task of a keyword's top `depth` organic results (10–100), the latest Ahrefs checked.
///
/// # Errors
/// [`AhrefsError::Config`] without a keyword.
pub fn serp_task(keyword: &str, market: &Market, depth: u32) -> Result<Value, AhrefsError> {
    let keyword = cleaned(&[keyword.to_owned()])?.remove(0);
    Ok(json!({
        "keyword": keyword,
        "country": market.country,
        "top_positions": depth.clamp(10, 100),
        "select": SERP.select(),
    }))
}

/// The host of an address.
fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Reads a `serp-overview` answer of `keyword`.
pub fn serp_from_result(keyword: &str, result: &[Value]) -> SerpPage {
    let mut page = SerpPage {
        keyword: keyword.trim().to_owned(),
        ..SerpPage::default()
    };
    let mut positions: Vec<&Value> = rows(result, "positions").iter().collect();
    positions.sort_by_key(|row| small(row, "position").unwrap_or(u32::MAX));
    let mut organic_rank = 0;
    for row in positions {
        let kinds: Vec<&str> = row
            .get("type")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let url = text(row, "url");
        let item = |kind: &str, rank: Option<u32>| SerpItem {
            kind: kind.to_owned(),
            rank,
            absolute: small(row, "position"),
            domain: url.as_deref().and_then(host_of),
            url: url.clone(),
            title: text(row, "title"),
            description: None,
        };
        if kinds.contains(&"organic") {
            organic_rank += 1;
            page.organic.push(item("organic", Some(organic_rank)));
        }
        for kind in kinds.iter().filter_map(|kind| feature_name(kind)) {
            if !page.features.iter().any(|kept| kept == kind) {
                page.features.push(kind.to_owned());
            }
            if !kinds.contains(&"organic") {
                page.other.push(item(kind, None));
            }
        }
    }
    page
}
