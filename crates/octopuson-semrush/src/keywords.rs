//! Keyword reports from Semrush: the numbers of given keywords, broad-match ideas, related
//! keywords, questions and a keyword's organic results, read into the platform's report types.

use octopuson_dataforseo::Market;
use octopuson_dataforseo::keywords::{KeywordData, KeywordList, Pattern};
use octopuson_dataforseo::serp::{SerpItem, SerpPage};
use serde_json::{Value, json};

use crate::{
    Report, SemrushError, database_of, features, host_of, intents, line_limit, lines, real, small,
    text, whole,
};

/// The numbers of up to [`MAX_BATCH`] keywords.
pub const OVERVIEW: Report = Report {
    kind: "phrase_these",
    columns: &["Ph", "Nq", "Cp", "Co", "Nr", "Kd", "In"],
    units: 10,
    per_request: false,
};

/// Keywords holding a seed's words (broad match).
pub const BROAD: Report = Report {
    kind: "phrase_fullsearch",
    columns: &["Ph", "Nq", "Cp", "Co", "Nr", "Kd", "In", "Fk"],
    units: 20,
    per_request: false,
};

/// Keywords related to a seed.
pub const RELATED: Report = Report {
    kind: "phrase_related",
    columns: &["Ph", "Nq", "Cp", "Co", "Nr", "Kd", "In", "Fk"],
    units: 40,
    per_request: false,
};

/// Questions holding a seed's words.
pub const QUESTIONS: Report = Report {
    kind: "phrase_questions",
    columns: &["Ph", "Nq", "Cp", "Co", "Nr", "Kd", "In"],
    units: 40,
    per_request: false,
};

/// The organic results of a keyword.
pub const SERP: Report = Report {
    kind: "phrase_organic",
    columns: &["Po", "Dn", "Ur", "Fk"],
    units: 10,
    per_request: false,
};

/// Most keywords one overview measures.
pub const MAX_BATCH: usize = 100;

/// Which keywords an ideas list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matching {
    /// Keywords holding every word of the seed, in any order.
    Terms,
    /// Keywords holding the seed as written.
    Phrase,
    /// Questions holding the seed's words.
    Questions,
}

fn cleaned(keywords: &[String]) -> Result<Vec<String>, SemrushError> {
    let mut kept: Vec<String> = Vec::new();
    for keyword in keywords {
        let keyword = keyword.trim().to_lowercase();
        // Semrush separates batch keywords with semicolons and filters with bars.
        if !keyword.is_empty() && !keyword.contains([';', '|']) && !kept.contains(&keyword) {
            kept.push(keyword);
        }
    }
    if kept.is_empty() {
        return Err(SemrushError::Config("no keyword given".to_owned()));
    }
    Ok(kept)
}

fn seed_task(
    report: &Report,
    seed: &str,
    market: &Market,
    limit: u32,
) -> Result<Value, SemrushError> {
    let seed = cleaned(&[seed.to_owned()])?.remove(0);
    let mut task = report.task();
    task["phrase"] = json!(seed);
    task["database"] = json!(database_of(&market.country)?);
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("nq_desc");
    Ok(task)
}

/// The task of the numbers of `keywords` (up to [`MAX_BATCH`]).
///
/// # Errors
/// [`SemrushError::Config`] without keywords, with too many, or for a country without a
/// database.
pub fn overview_task(keywords: &[String], market: &Market) -> Result<Value, SemrushError> {
    let keywords = cleaned(keywords)?;
    if keywords.len() > MAX_BATCH {
        return Err(SemrushError::Config(format!(
            "at most {MAX_BATCH} keywords at once"
        )));
    }
    let mut task = OVERVIEW.task();
    task["phrase"] = json!(keywords.join(";"));
    task["database"] = json!(database_of(&market.country)?);
    Ok(task)
}

/// The report an ideas list is read from.
pub const fn matching_report(matching: Matching) -> Report {
    match matching {
        Matching::Terms | Matching::Phrase => BROAD,
        Matching::Questions => QUESTIONS,
    }
}

/// The task of keyword ideas from `seed`, most searched first; a phrase match keeps only
/// keywords holding the seed as written.
///
/// # Errors
/// [`SemrushError::Config`] without a seed or for a country without a database.
pub fn matching_task(
    seed: &str,
    market: &Market,
    matching: Matching,
    limit: u32,
) -> Result<Value, SemrushError> {
    let mut task = seed_task(&matching_report(matching), seed, market, limit)?;
    if matching == Matching::Phrase {
        let phrase = task["phrase"].as_str().unwrap_or_default().to_owned();
        task["display_filter"] = json!(format!("+|Ph|Co|{phrase}"));
    }
    Ok(task)
}

/// The task of keywords matching `pattern` (`best * for dogs`): broad matches of its longest run
/// of words, kept when they begin and end with its first and last words (unless a star stands
/// there) and hold the others, most searched first.
///
/// # Errors
/// [`SemrushError::Config`] for words Semrush filters cannot hold (`|`) or a country without a
/// database.
pub fn pattern_task(pattern: &Pattern, market: &Market, limit: u32) -> Result<Value, SemrushError> {
    if pattern.parts.iter().any(|part| part.contains('|')) {
        return Err(SemrushError::Config(
            "keywords: a pattern cannot hold `|`".to_owned(),
        ));
    }
    let mut task = seed_task(&BROAD, pattern.seed(), market, limit)?;
    let last = pattern.parts.len().saturating_sub(1);
    let filters: Vec<String> = pattern
        .parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let operation = if index == 0 && !pattern.open_start {
                "Bw"
            } else if index == last && !pattern.open_end {
                "Ew"
            } else {
                "Co"
            };
            format!("+|Ph|{operation}|{part}")
        })
        .collect();
    task["display_filter"] = json!(filters.join("|"));
    Ok(task)
}

/// The task of keywords related to `seed`, most searched first.
///
/// # Errors
/// [`SemrushError::Config`] without a seed or for a country without a database.
pub fn related_task(seed: &str, market: &Market, limit: u32) -> Result<Value, SemrushError> {
    seed_task(&RELATED, seed, market, limit)
}

/// A keyword from a line of a keyword report.
pub fn keyword_data(line: &Value) -> Option<KeywordData> {
    let keyword = text(line, "Ph")?;
    let (intent, other_intents) = intents(line, "In");
    Some(KeywordData {
        keyword,
        volume: whole(line, "Nq"),
        cpc: real(line, "Cp"),
        competition: real(line, "Co"),
        difficulty: small(line, "Kd"),
        intent,
        other_intents,
        serp_features: features(line, "Fk"),
        results: whole(line, "Nr"),
        ..KeywordData::default()
    })
}

/// Reads a keyword report's answer; `total` is the lines read.
pub fn keyword_list_from_result(result: &[Value]) -> KeywordList {
    let keywords: Vec<KeywordData> = lines(result).iter().filter_map(keyword_data).collect();
    KeywordList {
        total: keywords.len() as u64,
        seed: None,
        keywords,
    }
}

/// The task of a keyword's top `depth` organic results (10–100).
///
/// # Errors
/// [`SemrushError::Config`] without a keyword or for a country without a database.
pub fn serp_task(keyword: &str, market: &Market, depth: u32) -> Result<Value, SemrushError> {
    let mut task = seed_task(&SERP, keyword, market, depth.clamp(10, 100))?;
    if let Some(fields) = task.as_object_mut() {
        fields.remove("display_sort");
    }
    Ok(task)
}

/// Reads a `phrase_organic` answer of `keyword`: its organic results in order, and the result
/// page's features.
pub fn serp_from_result(keyword: &str, result: &[Value]) -> SerpPage {
    let mut page = SerpPage {
        keyword: keyword.trim().to_owned(),
        ..SerpPage::default()
    };
    for (index, line) in lines(result).iter().enumerate() {
        for feature in features(line, "Fk") {
            if !page.features.contains(&feature) {
                page.features.push(feature);
            }
        }
        let Some(url) = text(line, "Ur") else {
            continue;
        };
        let rank = small(line, "Po")
            .filter(|rank| *rank > 0)
            .or_else(|| u32::try_from(index + 1).ok());
        page.organic.push(SerpItem {
            kind: "organic".to_owned(),
            rank,
            absolute: None,
            domain: text(line, "Dn").or_else(|| host_of(&url)),
            url: Some(url),
            title: None,
            description: None,
        });
    }
    page
}
