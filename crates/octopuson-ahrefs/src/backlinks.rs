//! Backlinks from Ahrefs' Site Explorer: a site's link profile and Domain Rating, its backlinks,
//! referring domains and anchors, and its referring domains and rating month by month, read
//! into the platform's report types.
//!
//! The authority shown is Ahrefs' Domain Rating (DR) and URL Rating (UR), 0–100, which pages
//! name as "Domain Rating by Ahrefs".

use octopuson_dataforseo::backlinks::{
    AnchorRow, BacklinkQuery, BacklinkRow, LinkHistoryPoint, LinkStatus, ReferringDomainRow,
    Summary,
};
use octopuson_dataforseo::target_domain;
use serde_json::{Value, json};

use crate::{
    AhrefsError, Report, column, first, flag, month_of, real, row_limit, rows, small, text, whole,
};

/// A site's live and all-time links (no `select`: every number comes).
pub const STATS: Report = Report {
    endpoint: "site-explorer/backlinks-stats",
    columns: &[
        column("live", 1),
        column("all_time", 1),
        column("live_refdomains", 5),
        column("all_time_refdomains", 5),
    ],
};

/// A domain's Domain Rating (no `select`).
pub const RATING: Report = Report {
    endpoint: "site-explorer/domain-rating",
    columns: &[column("domain_rating", 1), column("ahrefs_rank", 1)],
};

/// Backlinks, strongest linking pages first.
pub const BACKLINKS: Report = Report {
    endpoint: "site-explorer/all-backlinks",
    columns: &[
        column("url_from", 1),
        column("name_source", 1),
        column("title", 1),
        column("url_to", 1),
        column("anchor", 1),
        column("is_dofollow", 1),
        column("link_type", 1),
        column("url_rating_source", 1),
        column("domain_rating_source", 1),
        column("first_seen", 1),
        column("last_seen", 1),
        column("is_new", 1),
        column("is_lost", 1),
        column("ip_source", 1),
        column("links_external", 1),
    ],
};

/// Referring domains, strongest first.
pub const REFERRING_DOMAINS: Report = Report {
    endpoint: "site-explorer/refdomains",
    columns: &[
        column("domain", 1),
        column("domain_rating", 1),
        column("links_to_target", 1),
        column("dofollow_links", 1),
        column("first_seen", 1),
    ],
};

/// Anchors, most linking domains first.
pub const ANCHORS: Report = Report {
    endpoint: "site-explorer/anchors",
    columns: &[
        column("anchor", 1),
        column("links_to_target", 1),
        column("refdomains", 5),
        column("dofollow_links", 1),
        column("first_seen", 1),
    ],
};

/// Referring domains month by month (no `select`).
pub const REFERRING_HISTORY: Report = Report {
    endpoint: "site-explorer/refdomains-history",
    columns: &[column("date", 1), column("refdomains", 5)],
};

/// Domain Rating month by month (no `select`).
pub const RATING_HISTORY: Report = Report {
    endpoint: "site-explorer/domain-rating-history",
    columns: &[column("date", 1), column("domain_rating", 1)],
};

/// A target as Ahrefs takes it: an address is asked exactly, anything else as a domain with its
/// subdomains.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn target_task(input: &str) -> Result<Value, AhrefsError> {
    let target = octopuson_dataforseo::backlinks::target(input)
        .map_err(|error| AhrefsError::Config(error.to_string()))?;
    let page = target.contains("://");
    Ok(json!({
        "target": target,
        "mode": if page { "exact" } else { "subdomains" },
        "protocol": "both",
    }))
}

/// The task of a target's live links.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn stats_task(target: &str) -> Result<Value, AhrefsError> {
    let mut task = target_task(target)?;
    task["date"] = json!("today");
    Ok(task)
}

/// The task of the Domain Rating of a target's domain.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn rating_task(target: &str) -> Result<Value, AhrefsError> {
    let domain = target_domain(target);
    if domain.is_empty() {
        return Err(AhrefsError::Config("the target is empty".to_owned()));
    }
    Ok(json!({ "target": domain, "date": "today" }))
}

/// A link profile from a target's link numbers (`backlinks-stats`) and its Domain Rating.
pub fn summary_from_results(target: &str, stats: &[Value], rating: &[Value]) -> Summary {
    let numbers = first(stats).get("metrics").unwrap_or(&Value::Null);
    let rating = first(rating).get("domain_rating").unwrap_or(&Value::Null);
    Summary {
        target: target.trim().to_owned(),
        rank: small(rating, "domain_rating"),
        backlinks: whole(numbers, "live").unwrap_or_default(),
        referring_domains: whole(numbers, "live_refdomains").unwrap_or_default(),
        ..Summary::default()
    }
}

/// The task of a list of backlinks, strongest linking pages first.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target; [`AhrefsError::Unsupported`] for broken links.
pub fn backlinks_task(
    target: &str,
    query: BacklinkQuery,
    limit: u32,
) -> Result<Value, AhrefsError> {
    let mut task = target_task(target)?;
    task["select"] = json!(BACKLINKS.select());
    task["limit"] = json!(row_limit(limit));
    task["order_by"] = json!("url_rating_source:desc");
    task["aggregation"] = json!(if query.one_per_domain {
        "1_per_domain"
    } else {
        "all"
    });
    let mut filters: Vec<Value> = Vec::new();
    match query.status {
        LinkStatus::Live => task["history"] = json!("live"),
        LinkStatus::New => {
            task["history"] = json!("live");
            filters.push(json!({ "field": "is_new", "is": ["eq", true] }));
        }
        LinkStatus::Lost => {
            task["history"] = json!("all_time");
            filters.push(json!({ "field": "is_lost", "is": ["eq", true] }));
        }
        LinkStatus::Broken => {
            return Err(AhrefsError::Unsupported(
                "broken backlinks are not read from Ahrefs".to_owned(),
            ));
        }
    }
    if query.dofollow_only {
        filters.push(json!({ "field": "is_dofollow", "is": ["eq", true] }));
    }
    match filters.len() {
        0 => {}
        1 => task["where"] = filters.remove(0),
        _ => task["where"] = json!({ "and": filters }),
    }
    Ok(task)
}

/// The top-level domain of a host (`com`).
fn tld_of(host: &str) -> Option<String> {
    host.rsplit('.')
        .next()
        .filter(|tld| !tld.is_empty() && host.contains('.'))
        .map(str::to_owned)
}

/// Reads an `all-backlinks` answer.
pub fn backlinks_from_result(result: &[Value]) -> Vec<BacklinkRow> {
    rows(result, "backlinks")
        .iter()
        .filter_map(|row| {
            let domain_from = text(row, "name_source");
            Some(BacklinkRow {
                url_from: text(row, "url_from")?,
                tld: domain_from.as_deref().and_then(tld_of),
                domain_from,
                title: text(row, "title"),
                url_to: text(row, "url_to"),
                url_to_status: None,
                anchor: text(row, "anchor"),
                dofollow: flag(row, "is_dofollow"),
                kind: text(row, "link_type"),
                page_rank: small(row, "url_rating_source"),
                domain_rank: small(row, "domain_rating_source"),
                spam_score: None,
                first_seen: text(row, "first_seen"),
                last_seen: text(row, "last_seen"),
                is_new: flag(row, "is_new"),
                is_lost: flag(row, "is_lost"),
                is_broken: false,
                country: None,
                ip: text(row, "ip_source"),
                links_from_domain: None,
                page_external_links: whole(row, "links_external"),
                redirect_target: None,
            })
        })
        .collect()
}

/// The task of a target's referring domains, strongest first.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn referring_domains_task(target: &str, limit: u32) -> Result<Value, AhrefsError> {
    let mut task = target_task(target)?;
    task["select"] = json!(REFERRING_DOMAINS.select());
    task["limit"] = json!(row_limit(limit));
    task["order_by"] = json!("domain_rating:desc");
    task["history"] = json!("live");
    Ok(task)
}

/// Reads a `refdomains` answer.
pub fn referring_domains_from_result(result: &[Value]) -> Vec<ReferringDomainRow> {
    rows(result, "refdomains")
        .iter()
        .filter_map(|row| {
            Some(ReferringDomainRow {
                domain: text(row, "domain")?,
                rank: small(row, "domain_rating"),
                backlinks: whole(row, "links_to_target").unwrap_or_default(),
                nofollow_only: whole(row, "dofollow_links") == Some(0),
                spam_score: None,
                first_seen: text(row, "first_seen"),
            })
        })
        .collect()
}

/// The task of a target's anchors, most linking domains first.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn anchors_task(target: &str, limit: u32) -> Result<Value, AhrefsError> {
    let mut task = target_task(target)?;
    task["select"] = json!(ANCHORS.select());
    task["limit"] = json!(row_limit(limit));
    task["order_by"] = json!("refdomains:desc");
    task["history"] = json!("live");
    Ok(task)
}

/// Reads an `anchors` answer; Ahrefs does not count nofollow-only domains per anchor.
pub fn anchors_from_result(result: &[Value]) -> Vec<AnchorRow> {
    rows(result, "anchors")
        .iter()
        .filter_map(|row| {
            Some(AnchorRow {
                anchor: row.get("anchor")?.as_str()?.trim().to_owned(),
                backlinks: whole(row, "links_to_target").unwrap_or_default(),
                referring_domains: whole(row, "refdomains").unwrap_or_default(),
                referring_domains_nofollow: 0,
                first_seen: text(row, "first_seen"),
            })
        })
        .collect()
}

/// The task of a target's referring domains month by month since `date_from` (`yyyy-mm-dd`).
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn referring_history_task(target: &str, date_from: &str) -> Result<Value, AhrefsError> {
    let mut task = target_task(target)?;
    task["date_from"] = json!(date_from);
    task["history_grouping"] = json!("monthly");
    Ok(task)
}

/// The task of the Domain Rating of a target's domain month by month since `date_from`.
///
/// # Errors
/// [`AhrefsError::Config`] for an empty target.
pub fn rating_history_task(target: &str, date_from: &str) -> Result<Value, AhrefsError> {
    let domain = target_domain(target);
    if domain.is_empty() {
        return Err(AhrefsError::Config("the target is empty".to_owned()));
    }
    Ok(json!({ "target": domain, "date_from": date_from, "history_grouping": "monthly" }))
}

/// A link profile month by month, oldest first, from the referring domains history and the
/// Domain Rating history; Ahrefs gives no backlink counts or links won and lost by month.
pub fn history_from_results(referring: &[Value], ratings: &[Value]) -> Vec<LinkHistoryPoint> {
    let mut points: Vec<LinkHistoryPoint> = Vec::new();
    let mut point_at = |date: Option<&str>| -> Option<usize> {
        let month = month_of(date?)?;
        if let Some(index) = points.iter().position(|point| point.month == month) {
            return Some(index);
        }
        points.push(LinkHistoryPoint {
            month,
            ..LinkHistoryPoint::default()
        });
        Some(points.len() - 1)
    };
    let mut domains: Vec<(usize, u64)> = Vec::new();
    for row in rows(referring, "refdomains") {
        if let Some(index) = point_at(row.get("date").and_then(Value::as_str)) {
            domains.push((index, whole(row, "refdomains").unwrap_or_default()));
        }
    }
    let mut rated: Vec<(usize, Option<u32>)> = Vec::new();
    for row in rows(ratings, "domain_ratings") {
        if let Some(index) = point_at(row.get("date").and_then(Value::as_str)) {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            rated.push((
                index,
                real(row, "domain_rating").map(|rating| rating.round().clamp(0.0, 100.0) as u32),
            ));
        }
    }
    for (index, count) in domains {
        points[index].referring_domains = count;
    }
    for (index, rank) in rated {
        points[index].rank = rank;
    }
    points.sort_by(|left, right| left.month.cmp(&right.month));
    points
}
