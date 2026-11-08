//! A domain's reports from Semrush: its overview and monthly history, the keywords it ranks for
//! (organic, lost, paid), its pages and its organic competitors, read into the platform's
//! report types.
//!
//! Semrush gives no keywords by position band in its overview, so readers leave the bands at
//! zero; pages show only the totals.

use octopuson_dataforseo::Market;
use octopuson_dataforseo::labs::{DomainOverview, RankMetrics};
use octopuson_dataforseo::site::{
    Change, CompetitorRow, HistoryPoint, KeywordSet, PageRow, RankedKeyword, RankedKeywords,
};
use octopuson_dataforseo::target_domain;
use serde_json::{Value, json};

use crate::{
    Report, SemrushError, database_of, features, intents, line_limit, lines, position, real, small,
    text, whole,
};

/// A domain's numbers in one database (one line).
pub const OVERVIEW: Report = Report {
    kind: "domain_rank",
    columns: &["Dn", "Rk", "Or", "Ot", "Oc", "Ad", "At", "Ac"],
    units: 10,
    per_request: false,
};

/// A domain's numbers month by month.
pub const HISTORY: Report = Report {
    kind: "domain_rank_history",
    columns: &["Rk", "Or", "Ot", "Oc", "Ad", "At", "Ac", "Dt"],
    units: 10,
    per_request: false,
};

/// The organic keywords of a domain.
pub const ORGANIC: Report = Report {
    kind: "domain_organic",
    columns: &[
        "Ph", "Po", "Pp", "Ur", "Nq", "Cp", "Co", "Kd", "Tg", "Fk", "In",
    ],
    units: 10,
    per_request: false,
};

/// The keywords a domain buys ads for.
pub const PAID: Report = Report {
    kind: "domain_adwords",
    columns: &["Ph", "Po", "Pp", "Ur", "Nq", "Cp", "Co", "Tg"],
    units: 20,
    per_request: false,
};

/// A domain's pages by organic traffic.
pub const PAGES: Report = Report {
    kind: "domain_organic_unique",
    columns: &["Ur", "Pc", "Tg"],
    units: 10,
    per_request: false,
};

/// The domains ranking for the same keywords.
pub const COMPETITORS: Report = Report {
    kind: "domain_organic_organic",
    columns: &["Dn", "Np", "Or", "Ot", "Oc"],
    units: 40,
    per_request: false,
};

/// A task of `report` about `domain` in `market`'s database.
fn domain_task(report: &Report, domain: &str, market: &Market) -> Result<Value, SemrushError> {
    let target = target_domain(domain);
    if target.is_empty() {
        return Err(SemrushError::Config("the domain is empty".to_owned()));
    }
    let mut task = report.task();
    task["domain"] = json!(target);
    task["database"] = json!(database_of(&market.country)?);
    Ok(task)
}

/// Organic or paid numbers of a line: keywords, traffic and its value.
fn metrics(line: &Value, keywords: &str, traffic: &str, cost: &str) -> RankMetrics {
    RankMetrics {
        keywords: whole(line, keywords).unwrap_or_default(),
        traffic: real(line, traffic).unwrap_or_default(),
        traffic_value_usd: real(line, cost).unwrap_or_default(),
        ..RankMetrics::default()
    }
}

// ------------------------------------------------------------------------------- Overview

/// The task of a domain's numbers.
///
/// # Errors
/// [`SemrushError::Config`] for an empty domain or a country without a database.
pub fn overview_task(domain: &str, market: &Market) -> Result<Value, SemrushError> {
    domain_task(&OVERVIEW, domain, market)
}

/// Reads a `domain_rank` answer; nothing found is a domain with no rankings.
pub fn overview_from_result(target: &str, result: &[Value]) -> DomainOverview {
    let line = lines(result).first().unwrap_or(&Value::Null);
    DomainOverview {
        target: target_domain(target),
        organic: metrics(line, "Or", "Ot", "Oc"),
        paid: metrics(line, "Ad", "At", "Ac"),
    }
}

// ------------------------------------------------------------------------------- History

/// The task of a domain's last `months` months, newest first.
///
/// # Errors
/// [`SemrushError::Config`] for an empty domain or a country without a database.
pub fn history_task(domain: &str, market: &Market, months: u32) -> Result<Value, SemrushError> {
    let mut task = domain_task(&HISTORY, domain, market)?;
    task["display_limit"] = json!(months.clamp(1, 240));
    task["display_sort"] = json!("dt_desc");
    Ok(task)
}

/// Reads a `domain_rank_history` answer, oldest month first.
pub fn history_from_result(result: &[Value]) -> Vec<HistoryPoint> {
    let mut points: Vec<HistoryPoint> = lines(result)
        .iter()
        .filter_map(|line| {
            // `20181215`: the 15th stands for the month.
            let date = text(line, "Dt")?;
            let year = date.get(..4)?.parse().ok()?;
            let month = date.get(4..6)?.parse().ok()?;
            Some(HistoryPoint {
                year,
                month,
                organic: metrics(line, "Or", "Ot", "Oc"),
                paid: metrics(line, "Ad", "At", "Ac"),
            })
        })
        .collect();
    points.sort_by_key(|point| (point.year, point.month));
    points.dedup_by_key(|point| (point.year, point.month));
    points
}

// --------------------------------------------------------------------------- Ranked keywords

/// The report a keyword set is read from.
pub const fn keywords_report(set: KeywordSet) -> Report {
    match set {
        KeywordSet::Paid => PAID,
        KeywordSet::Organic | KeywordSet::Lost => ORGANIC,
    }
}

/// The task of one set of a domain's keywords: organic ones by traffic, ones lost since last
/// month by search volume, or paid ones by ad traffic.
///
/// # Errors
/// [`SemrushError::Config`] for an empty domain or a country without a database.
pub fn keywords_task(
    domain: &str,
    market: &Market,
    limit: u32,
    set: KeywordSet,
) -> Result<Value, SemrushError> {
    let mut task = domain_task(&keywords_report(set), domain, market)?;
    task["display_limit"] = json!(line_limit(limit));
    match set {
        KeywordSet::Organic | KeywordSet::Paid => task["display_sort"] = json!("tr_desc"),
        KeywordSet::Lost => {
            task["display_positions"] = json!("lost");
            task["display_sort"] = json!("nq_desc");
        }
    }
    Ok(task)
}

fn ranked_keyword(line: &Value) -> Option<RankedKeyword> {
    let keyword = text(line, "Ph")?;
    let now = position(line, "Po");
    let before = position(line, "Pp");
    let change = match (now, before) {
        (Some(_), None) => Change::New,
        (Some(now), Some(before)) if now < before => Change::Up,
        (Some(now), Some(before)) if now > before => Change::Down,
        _ => Change::Same,
    };
    let cpc = real(line, "Cp");
    let traffic = real(line, "Tg").unwrap_or_default();
    let (intent, _) = intents(line, "In");
    Some(RankedKeyword {
        keyword,
        position: now,
        absolute_position: None,
        previous_position: before,
        change,
        url: text(line, "Ur"),
        volume: whole(line, "Nq"),
        difficulty: small(line, "Kd"),
        cpc,
        competition: real(line, "Co"),
        intent,
        traffic,
        traffic_value_usd: traffic * cpc.unwrap_or_default(),
        serp_features: features(line, "Fk"),
        ad: None,
    })
}

/// Reads a `domain_organic` or `domain_adwords` answer; `total` is the lines read.
pub fn keywords_from_result(result: &[Value]) -> RankedKeywords {
    let keywords: Vec<RankedKeyword> = lines(result).iter().filter_map(ranked_keyword).collect();
    RankedKeywords {
        total: keywords.len() as u64,
        keywords,
    }
}

// ------------------------------------------------------------------------------------ Pages

/// The task of a domain's pages, most organic traffic first.
///
/// # Errors
/// [`SemrushError::Config`] for an empty domain or a country without a database.
pub fn pages_task(domain: &str, market: &Market, limit: u32) -> Result<Value, SemrushError> {
    let mut task = domain_task(&PAGES, domain, market)?;
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("tg_desc");
    Ok(task)
}

/// Reads a `domain_organic_unique` answer.
pub fn pages_from_result(result: &[Value]) -> Vec<PageRow> {
    lines(result)
        .iter()
        .filter_map(|line| {
            Some(PageRow {
                url: text(line, "Ur")?,
                organic: RankMetrics {
                    keywords: whole(line, "Pc").unwrap_or_default(),
                    traffic: real(line, "Tg").unwrap_or_default(),
                    ..RankMetrics::default()
                },
            })
        })
        .collect()
}

// ------------------------------------------------------------------------------ Competitors

/// The task of a domain's organic competitors, most shared keywords first.
///
/// # Errors
/// [`SemrushError::Config`] for an empty domain or a country without a database.
pub fn competitors_task(domain: &str, market: &Market, limit: u32) -> Result<Value, SemrushError> {
    let mut task = domain_task(&COMPETITORS, domain, market)?;
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("np_desc");
    Ok(task)
}

/// Reads a `domain_organic_organic` answer, leaving out the domain itself.
pub fn competitors_from_result(target: &str, result: &[Value]) -> Vec<CompetitorRow> {
    let own = target_domain(target);
    lines(result)
        .iter()
        .filter_map(|line| {
            let domain = text(line, "Dn")?;
            if target_domain(&domain) == own {
                return None;
            }
            Some(CompetitorRow {
                shared_keywords: whole(line, "Np").unwrap_or_default(),
                average_position: None,
                shared_traffic: 0.0,
                keywords: whole(line, "Or").unwrap_or_default(),
                traffic: real(line, "Ot").unwrap_or_default(),
                traffic_value_usd: real(line, "Oc").unwrap_or_default(),
                domain,
            })
        })
        .collect()
}
