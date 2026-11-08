//! Site Explorer reports from Ahrefs: a domain's overview and history, the keywords it ranks
//! for, its best pages and its organic competitors, read into the platform's report types.
//!
//! Each report has a task builder (the request), a reader of the kept result list and its
//! [`Report`] (endpoint, columns and units). Ahrefs counts keywords in the top 3 together, so
//! readers put them in `pos_2_3` and leave `pos_1` at zero; pages show them as one group.
//! Ahrefs holds money in US cents; readers give dollars.

use octopuson_dataforseo::Market;
use octopuson_dataforseo::labs::{DomainOverview, RankMetrics};
use octopuson_dataforseo::site::{
    Change, CompetitorRow, HistoryPoint, KeywordSet, PageRow, RankedKeyword, RankedKeywords,
};
use octopuson_dataforseo::target_domain;
use serde_json::{Value, json};

use crate::query::INTENTS;
use crate::{
    AhrefsError, Report, column, dollars, first, flag, month_of, real, row_limit, rows, small,
    text, whole,
};

/// Days a keyword's position is compared with.
pub const COMPARED_DAYS: u32 = 30;

/// A domain's numbers today (no `select`: every metric comes).
pub const METRICS: Report = Report {
    endpoint: "site-explorer/metrics",
    columns: &[
        column("org_keywords", 1),
        column("org_keywords_1_3", 1),
        column("org_traffic", 10),
        column("org_cost", 10),
        column("paid_keywords", 1),
        column("paid_pages", 1),
        column("paid_traffic", 10),
        column("paid_cost", 10),
    ],
};

/// A domain's keywords by position band, month by month.
pub const KEYWORDS_HISTORY: Report = Report {
    endpoint: "site-explorer/keywords-history",
    columns: &[
        column("date", 1),
        column("top3", 1),
        column("top4_10", 1),
        column("top11_20", 1),
        column("top21_50", 1),
        column("top51_plus", 1),
    ],
};

/// A domain's traffic and its value, month by month.
pub const METRICS_HISTORY: Report = Report {
    endpoint: "site-explorer/metrics-history",
    columns: &[
        column("date", 1),
        column("org_traffic", 10),
        column("org_cost", 10),
        column("paid_traffic", 10),
        column("paid_cost", 10),
    ],
};

/// The keywords a domain ranks for, compared with [`COMPARED_DAYS`] before.
pub const ORGANIC_KEYWORDS: Report = Report {
    endpoint: "site-explorer/organic-keywords",
    columns: &[
        column("keyword", 1),
        column("best_position", 1),
        column("best_position_prev", 1),
        column("best_position_url", 1),
        column("volume", 10),
        column("keyword_difficulty", 10),
        column("cpc", 1),
        column("sum_traffic", 10),
        column("serp_features", 1),
        column("is_informational", 1),
        column("is_navigational", 1),
        column("is_commercial", 1),
        column("is_transactional", 1),
        column("status", 1),
    ],
};

/// A domain's pages by organic traffic.
pub const TOP_PAGES: Report = Report {
    endpoint: "site-explorer/top-pages",
    columns: &[
        column("url", 1),
        column("sum_traffic", 10),
        column("keywords", 1),
        column("value", 10),
    ],
};

/// The domains ranking for the same keywords.
pub const COMPETITORS: Report = Report {
    endpoint: "site-explorer/organic-competitors",
    columns: &[
        column("competitor_domain", 1),
        column("keywords_common", 1),
        column("keywords_competitor", 1),
        column("traffic", 10),
        column("value", 10),
    ],
};

/// The fields every Site Explorer task of a domain has.
fn domain_task(domain: &str, market: &Market) -> Result<(String, Value), AhrefsError> {
    let target = target_domain(domain);
    if target.is_empty() {
        return Err(AhrefsError::Config("the domain is empty".to_owned()));
    }
    let task = json!({
        "target": target,
        "mode": "subdomains",
        "protocol": "both",
        "country": market.country,
    });
    Ok((target, task))
}

/// The day a history of `months` months starts, counted back from today.
fn history_start(months: u32) -> String {
    format!("today-{}", months.clamp(1, 120) * 31)
}

// ------------------------------------------------------------------------------- Overview

/// The task of a domain's numbers today.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty domain.
pub fn metrics_task(domain: &str, market: &Market) -> Result<Value, AhrefsError> {
    let (_, mut task) = domain_task(domain, market)?;
    task["date"] = json!("today");
    Ok(task)
}

/// The task of a domain's keywords by position band over the last `months` months.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty domain.
pub fn keywords_history_task(
    domain: &str,
    market: &Market,
    months: u32,
) -> Result<Value, AhrefsError> {
    let (_, mut task) = domain_task(domain, market)?;
    task["date_from"] = json!(history_start(months));
    task["history_grouping"] = json!("monthly");
    task["select"] = json!(KEYWORDS_HISTORY.select());
    Ok(task)
}

/// The task of a domain's traffic over the last `months` months.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty domain.
pub fn metrics_history_task(
    domain: &str,
    market: &Market,
    months: u32,
) -> Result<Value, AhrefsError> {
    let (_, mut task) = domain_task(domain, market)?;
    task["date_from"] = json!(history_start(months));
    task["history_grouping"] = json!("monthly");
    task["select"] = json!(METRICS_HISTORY.select());
    Ok(task)
}

/// Keywords by position band from one month of a keywords history.
fn bands(point: &Value, organic: &mut RankMetrics) {
    let band = |name: &str| whole(point, name).unwrap_or_default();
    organic.pos_1 = 0;
    organic.pos_2_3 = band("top3");
    organic.pos_4_10 = band("top4_10");
    organic.pos_11_20 = band("top11_20");
    organic.pos_21_100 = band("top21_50") + band("top51_plus");
}

/// A domain's rankings from its numbers today (`metrics`) and its latest month of keywords by
/// position band (`keywords_history`); without the bands only the top 3 is known.
pub fn overview_from_results(
    target: &str,
    metrics: &[Value],
    positions: &[Value],
) -> DomainOverview {
    let numbers = first(metrics).get("metrics").unwrap_or(&Value::Null);
    let count = |name: &str| whole(numbers, name).unwrap_or_default();
    #[allow(clippy::cast_precision_loss)]
    let mut organic = RankMetrics {
        keywords: count("org_keywords"),
        traffic: count("org_traffic") as f64,
        traffic_value_usd: dollars(numbers, "org_cost").unwrap_or_default(),
        pos_2_3: count("org_keywords_1_3"),
        ..RankMetrics::default()
    };
    let latest = rows(positions, "keywords")
        .iter()
        .filter(|point| point.get("date").and_then(Value::as_str).is_some())
        .max_by(|left, right| {
            let date = |point: &Value| {
                point
                    .get("date")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            date(left).cmp(&date(right))
        });
    if let Some(point) = latest {
        bands(point, &mut organic);
    }
    #[allow(clippy::cast_precision_loss)]
    let paid = RankMetrics {
        keywords: count("paid_keywords"),
        traffic: count("paid_traffic") as f64,
        traffic_value_usd: dollars(numbers, "paid_cost").unwrap_or_default(),
        ..RankMetrics::default()
    };
    DomainOverview {
        target: target_domain(target),
        organic,
        paid,
    }
}

// ------------------------------------------------------------------------------- History

/// A domain's months, oldest first, from its traffic history (`metrics_history`) and its
/// keywords history.
pub fn history_from_results(traffic: &[Value], positions: &[Value]) -> Vec<HistoryPoint> {
    let mut points: Vec<HistoryPoint> = Vec::new();
    let mut point_of = |date: &str| -> Option<usize> {
        let month = month_of(date)?;
        let (year, number) = month.split_once('-')?;
        let (year, number): (u32, u32) = (year.parse().ok()?, number.parse().ok()?);
        if let Some(index) = points
            .iter()
            .position(|point| point.year == year && point.month == number)
        {
            return Some(index);
        }
        points.push(HistoryPoint {
            year,
            month: number,
            ..HistoryPoint::default()
        });
        Some(points.len() - 1)
    };
    let mut filled: Vec<(usize, Value, bool)> = Vec::new();
    for row in rows(traffic, "metrics") {
        if let Some(index) = row
            .get("date")
            .and_then(Value::as_str)
            .and_then(&mut point_of)
        {
            filled.push((index, row.clone(), true));
        }
    }
    for row in rows(positions, "keywords") {
        if let Some(index) = row
            .get("date")
            .and_then(Value::as_str)
            .and_then(&mut point_of)
        {
            filled.push((index, row.clone(), false));
        }
    }
    for (index, row, is_traffic) in filled {
        let point = &mut points[index];
        if is_traffic {
            point.organic.traffic = real(&row, "org_traffic").unwrap_or_default();
            point.organic.traffic_value_usd = dollars(&row, "org_cost").unwrap_or_default();
            point.paid.traffic = real(&row, "paid_traffic").unwrap_or_default();
            point.paid.traffic_value_usd = dollars(&row, "paid_cost").unwrap_or_default();
        } else {
            bands(&row, &mut point.organic);
            point.organic.keywords = point.organic.pos_2_3
                + point.organic.pos_4_10
                + point.organic.pos_11_20
                + point.organic.pos_21_100;
        }
    }
    points.sort_by_key(|point| (point.year, point.month));
    points
}

// --------------------------------------------------------------------------- Ranked keywords

/// The task of one set of a domain's keywords: organic ones by traffic, or lost ones (ranking
/// [`COMPARED_DAYS`] ago and not now) by search volume.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty domain; [`AhrefsError::Unsupported`] for paid keywords.
pub fn organic_keywords_task(
    domain: &str,
    market: &Market,
    limit: u32,
    set: KeywordSet,
) -> Result<Value, AhrefsError> {
    let (_, mut task) = domain_task(domain, market)?;
    task["date"] = json!("today");
    task["date_compared"] = json!(format!("today-{COMPARED_DAYS}"));
    task["select"] = json!(ORGANIC_KEYWORDS.select());
    task["limit"] = json!(row_limit(limit));
    match set {
        KeywordSet::Organic => {
            task["where"] = json!({ "field": "status", "is": ["neq", "right"] });
            task["order_by"] = json!("sum_traffic:desc");
        }
        KeywordSet::Lost => {
            task["where"] = json!({ "field": "status", "is": ["eq", "right"] });
            task["order_by"] = json!("volume:desc");
        }
        KeywordSet::Paid => {
            return Err(AhrefsError::Unsupported(
                "paid keywords are not read from Ahrefs".to_owned(),
            ));
        }
    }
    Ok(task)
}

/// The main intent of a row holding Ahrefs' intent flags (`is_commercial` …), and the others.
pub(crate) fn intents_of(flags: impl Fn(&str) -> bool) -> (Option<String>, Vec<String>) {
    let found: Vec<String> = INTENTS
        .iter()
        .filter(|(_, flag)| flags(flag))
        .map(|(name, _)| (*name).to_owned())
        .collect();
    let mut found = found.into_iter();
    (found.next(), found.collect())
}

/// The platform's name of an Ahrefs SERP feature, `None` for ones it does not show.
pub fn feature_name(ahrefs: &str) -> Option<&'static str> {
    Some(match ahrefs {
        "snippet" => "featured_snippet",
        "ai_overview" => "ai_overview",
        "local_pack" | "local_teaser" => "local_pack",
        "news" | "article" => "top_stories",
        "image" => "images",
        "video" => "video",
        "discussion" => "discussions_and_forums",
        "tweet" => "twitter",
        "paid_top" | "paid_bottom" | "paid_right" => "paid",
        "shopping" | "organic_shopping" => "shopping",
        "knowledge_card" | "knowledge_panel" => "knowledge_graph",
        "question" => "people_also_ask",
        "sitelink" => "sitelinks",
        "review" => "reviews",
        _ => return None,
    })
}

/// The platform's names of a row's SERP features, in order, without repeats.
pub(crate) fn features(value: &Value, field: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in value
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(feature_name)
    {
        if !names.iter().any(|kept| kept == name) {
            names.push(name.to_owned());
        }
    }
    names
}

fn ranked_keyword(row: &Value) -> Option<RankedKeyword> {
    let keyword = text(row, "keyword")?;
    let position = small(row, "best_position");
    let previous = small(row, "best_position_prev");
    let status = row.get("status").and_then(Value::as_str).unwrap_or("both");
    let change = match (status, position, previous) {
        ("left", ..) | (_, Some(_), None) => Change::New,
        (_, Some(now), Some(before)) if now < before => Change::Up,
        (_, Some(now), Some(before)) if now > before => Change::Down,
        _ => Change::Same,
    };
    let cpc = dollars(row, "cpc");
    let traffic = real(row, "sum_traffic").unwrap_or_default();
    let (intent, _) = intents_of(|name| flag(row, name));
    Some(RankedKeyword {
        keyword,
        position,
        absolute_position: None,
        previous_position: previous,
        change,
        url: text(row, "best_position_url"),
        volume: whole(row, "volume"),
        difficulty: small(row, "keyword_difficulty"),
        cpc,
        competition: None,
        intent,
        traffic,
        traffic_value_usd: traffic * cpc.unwrap_or_default(),
        serp_features: features(row, "serp_features"),
        ad: None,
    })
}

/// Reads an `organic-keywords` answer; Ahrefs does not count every row, so `total` is the rows
/// read.
pub fn ranked_keywords_from_result(result: &[Value]) -> RankedKeywords {
    let keywords: Vec<RankedKeyword> = rows(result, "keywords")
        .iter()
        .filter_map(ranked_keyword)
        .collect();
    RankedKeywords {
        total: keywords.len() as u64,
        keywords,
    }
}

// ------------------------------------------------------------------------------------ Pages

/// The task of a domain's pages, most organic traffic first.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty domain.
pub fn pages_task(domain: &str, market: &Market, limit: u32) -> Result<Value, AhrefsError> {
    let (_, mut task) = domain_task(domain, market)?;
    task["date"] = json!("today");
    task["select"] = json!(TOP_PAGES.select());
    task["limit"] = json!(row_limit(limit));
    task["order_by"] = json!("sum_traffic:desc");
    Ok(task)
}

/// Reads a `top-pages` answer; Ahrefs gives no position bands of a page.
pub fn pages_from_result(result: &[Value]) -> Vec<PageRow> {
    rows(result, "pages")
        .iter()
        .filter_map(|row| {
            Some(PageRow {
                url: text(row, "url")?,
                organic: RankMetrics {
                    keywords: whole(row, "keywords").unwrap_or_default(),
                    traffic: real(row, "sum_traffic").unwrap_or_default(),
                    traffic_value_usd: dollars(row, "value").unwrap_or_default(),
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
/// [`AhrefsError::Config`] for an empty domain.
pub fn competitors_task(domain: &str, market: &Market, limit: u32) -> Result<Value, AhrefsError> {
    let (_, mut task) = domain_task(domain, market)?;
    task["date"] = json!("today");
    task["select"] = json!(COMPETITORS.select());
    task["limit"] = json!(row_limit(limit));
    task["order_by"] = json!("keywords_common:desc");
    Ok(task)
}

/// Reads an `organic-competitors` answer, leaving out the domain itself; Ahrefs gives each
/// competitor's whole traffic, not the traffic of the shared keywords.
pub fn competitors_from_result(target: &str, result: &[Value]) -> Vec<CompetitorRow> {
    let own = target_domain(target);
    rows(result, "competitors")
        .iter()
        .filter_map(|row| {
            let domain = text(row, "competitor_domain")?;
            if target_domain(&domain) == own {
                return None;
            }
            let shared = whole(row, "keywords_common").unwrap_or_default();
            Some(CompetitorRow {
                shared_keywords: shared,
                average_position: None,
                shared_traffic: 0.0,
                keywords: shared + whole(row, "keywords_competitor").unwrap_or_default(),
                traffic: real(row, "traffic").unwrap_or_default(),
                traffic_value_usd: dollars(row, "value").unwrap_or_default(),
                domain,
            })
        })
        .collect()
}
