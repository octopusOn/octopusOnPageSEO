//! Backlinks from Semrush (`/analytics/v1/`): a site's link profile, its backlinks, referring
//! domains and anchors, and its links week by week, read into the platform's report types.
//!
//! The authority shown is Semrush's Authority Score (AS), 0–100.

use octopuson_dataforseo::backlinks::{
    AnchorRow, BacklinkQuery, BacklinkRow, LinkHistoryPoint, LinkStatus, ReferringDomainRow, Share,
    Summary,
};
use octopuson_dataforseo::target_domain;
use serde_json::{Value, json};

use crate::{Report, SemrushError, day_of, flag, host_of, line_limit, lines, small, text, whole};

/// A site's link profile (priced per request).
pub const OVERVIEW: Report = Report {
    kind: "backlinks_overview",
    columns: &[
        "ascore",
        "total",
        "domains_num",
        "urls_num",
        "ips_num",
        "ipclassc_num",
        "follows_num",
        "nofollows_num",
        "sponsored_num",
        "ugc_num",
        "texts_num",
        "images_num",
        "forms_num",
        "frames_num",
    ],
    units: 40,
    per_request: true,
};

/// Backlinks, strongest linking pages first.
pub const BACKLINKS: Report = Report {
    kind: "backlinks",
    columns: &[
        "page_ascore",
        "source_url",
        "source_title",
        "target_url",
        "anchor",
        "nofollow",
        "image",
        "external_num",
        "first_seen",
        "last_seen",
        "newlink",
        "lostlink",
    ],
    units: 40,
    per_request: false,
};

/// Referring domains, strongest first.
pub const REFERRING_DOMAINS: Report = Report {
    kind: "backlinks_refdomains",
    columns: &[
        "domain_ascore",
        "domain",
        "backlinks_num",
        "ip",
        "country",
        "first_seen",
        "last_seen",
    ],
    units: 40,
    per_request: false,
};

/// Anchors, most linking domains first.
pub const ANCHORS: Report = Report {
    kind: "backlinks_anchors",
    columns: &[
        "anchor",
        "domains_num",
        "backlinks_num",
        "first_seen",
        "last_seen",
    ],
    units: 40,
    per_request: false,
};

/// A root domain's backlinks and referring domains, week by week, newest first.
pub const HISTORY: Report = Report {
    kind: "backlinks_historical",
    columns: &["date", "backlinks_num", "domains_num", "score"],
    units: 40,
    per_request: false,
};

/// A target as Semrush takes it: an address as a page, a bare registrable domain as the root
/// domain, a host with a subdomain as that domain.
///
/// # Errors
/// [`SemrushError::Config`] for an empty target.
pub fn target_task(report: &Report, input: &str) -> Result<Value, SemrushError> {
    let target = octopuson_dataforseo::backlinks::target(input)
        .map_err(|error| SemrushError::Config(error.to_string()))?;
    let kind = if target.contains("://") {
        "url"
    } else if target.matches('.').count() <= 1 {
        "root_domain"
    } else {
        "domain"
    };
    let mut task = report.task();
    task["target"] = json!(target);
    task["target_type"] = json!(kind);
    Ok(task)
}

/// The task of a site's link profile.
///
/// # Errors
/// [`SemrushError::Config`] for an empty target.
pub fn summary_task(target: &str) -> Result<Value, SemrushError> {
    target_task(&OVERVIEW, target)
}

/// Reads a `backlinks_overview` answer.
pub fn summary_from_result(target: &str, result: &[Value]) -> Summary {
    let line = lines(result).first().unwrap_or(&Value::Null);
    let count = |code: &str| whole(line, code).unwrap_or_default();
    let shares = |pairs: &[(&str, &str)]| -> Vec<Share> {
        let mut shares: Vec<Share> = pairs
            .iter()
            .map(|(name, code)| Share {
                name: (*name).to_owned(),
                count: count(code),
            })
            .filter(|share| share.count > 0)
            .collect();
        shares.sort_by_key(|share| std::cmp::Reverse(share.count));
        shares
    };
    Summary {
        target: target.trim().to_owned(),
        rank: small(line, "ascore"),
        backlinks: count("total"),
        referring_domains: count("domains_num"),
        referring_ips: count("ips_num"),
        referring_subnets: count("ipclassc_num"),
        referring_pages: count("urls_num"),
        attributes: shares(&[
            ("nofollow", "nofollows_num"),
            ("sponsored", "sponsored_num"),
            ("ugc", "ugc_num"),
        ]),
        link_types: shares(&[
            ("anchor", "texts_num"),
            ("image", "images_num"),
            ("form", "forms_num"),
            ("frame", "frames_num"),
        ]),
        ..Summary::default()
    }
}

/// The task of a list of backlinks, strongest linking pages first.
///
/// # Errors
/// [`SemrushError::Config`] for an empty target; [`SemrushError::Unsupported`] for broken links
/// or one link per domain.
pub fn backlinks_task(
    target: &str,
    query: BacklinkQuery,
    limit: u32,
) -> Result<Value, SemrushError> {
    if query.one_per_domain {
        return Err(SemrushError::Unsupported(
            "one backlink per domain is not read from Semrush".to_owned(),
        ));
    }
    let mut task = target_task(&BACKLINKS, target)?;
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("page_ascore_desc");
    let mut filters: Vec<&str> = Vec::new();
    match query.status {
        LinkStatus::Live => {}
        LinkStatus::New => filters.push("+|type||newlink"),
        LinkStatus::Lost => filters.push("+|type||lostlink"),
        LinkStatus::Broken => {
            return Err(SemrushError::Unsupported(
                "broken backlinks are not read from Semrush".to_owned(),
            ));
        }
    }
    if query.dofollow_only {
        filters.push("+|type||follow");
    }
    if !filters.is_empty() {
        task["display_filter"] = json!(filters.join("|"));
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

/// Reads a `backlinks` answer.
pub fn backlinks_from_result(result: &[Value]) -> Vec<BacklinkRow> {
    lines(result)
        .iter()
        .filter_map(|line| {
            let url_from = text(line, "source_url")?;
            let domain_from = host_of(&url_from);
            Some(BacklinkRow {
                tld: domain_from.as_deref().and_then(tld_of),
                domain_from,
                title: text(line, "source_title"),
                url_to: text(line, "target_url"),
                anchor: text(line, "anchor"),
                dofollow: !flag(line, "nofollow"),
                kind: Some(
                    if flag(line, "image") {
                        "image"
                    } else {
                        "anchor"
                    }
                    .to_owned(),
                ),
                page_rank: small(line, "page_ascore"),
                first_seen: day_of(line, "first_seen"),
                last_seen: day_of(line, "last_seen"),
                is_new: flag(line, "newlink"),
                is_lost: flag(line, "lostlink"),
                page_external_links: whole(line, "external_num"),
                url_from,
                ..BacklinkRow::default()
            })
        })
        .collect()
}

/// The task of a target's referring domains, strongest first.
///
/// # Errors
/// [`SemrushError::Config`] for an empty target.
pub fn referring_domains_task(target: &str, limit: u32) -> Result<Value, SemrushError> {
    let mut task = target_task(&REFERRING_DOMAINS, target)?;
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("domain_ascore_desc");
    Ok(task)
}

/// Reads a `backlinks_refdomains` answer.
pub fn referring_domains_from_result(result: &[Value]) -> Vec<ReferringDomainRow> {
    lines(result)
        .iter()
        .filter_map(|line| {
            Some(ReferringDomainRow {
                domain: text(line, "domain")?,
                rank: small(line, "domain_ascore"),
                backlinks: whole(line, "backlinks_num").unwrap_or_default(),
                nofollow_only: false,
                spam_score: None,
                first_seen: day_of(line, "first_seen"),
            })
        })
        .collect()
}

/// The task of a target's anchors, most linking domains first.
///
/// # Errors
/// [`SemrushError::Config`] for an empty target.
pub fn anchors_task(target: &str, limit: u32) -> Result<Value, SemrushError> {
    let mut task = target_task(&ANCHORS, target)?;
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("domains_num_desc");
    Ok(task)
}

/// Reads a `backlinks_anchors` answer; Semrush does not count nofollow-only domains per anchor.
pub fn anchors_from_result(result: &[Value]) -> Vec<AnchorRow> {
    lines(result)
        .iter()
        .filter_map(|line| {
            Some(AnchorRow {
                anchor: line.get("anchor")?.as_str()?.trim().to_owned(),
                backlinks: whole(line, "backlinks_num").unwrap_or_default(),
                referring_domains: whole(line, "domains_num").unwrap_or_default(),
                referring_domains_nofollow: 0,
                first_seen: day_of(line, "first_seen"),
            })
        })
        .collect()
}

/// The task of a domain's links over about `months` months (Semrush counts them weekly, so five
/// lines a month are asked).
///
/// # Errors
/// [`SemrushError::Config`] for an empty target.
pub fn history_task(target: &str, months: u32) -> Result<Value, SemrushError> {
    let domain = target_domain(target);
    if domain.is_empty() {
        return Err(SemrushError::Config("the target is empty".to_owned()));
    }
    let mut task = HISTORY.task();
    task["target"] = json!(domain);
    task["target_type"] = json!("root_domain");
    task["display_limit"] = json!(months.clamp(1, 120) * 5);
    Ok(task)
}

/// Reads a `backlinks_historical` answer month by month, oldest first: each month's latest week.
pub fn history_from_result(result: &[Value]) -> Vec<LinkHistoryPoint> {
    let mut weeks: Vec<(String, &Value)> = lines(result)
        .iter()
        .filter_map(|line| Some((day_of(line, "date")?, line)))
        .collect();
    weeks.sort_by(|left, right| left.0.cmp(&right.0));
    let mut points: Vec<LinkHistoryPoint> = Vec::new();
    for (day, line) in weeks {
        let month = day.chars().take(7).collect::<String>();
        let point = LinkHistoryPoint {
            month: month.clone(),
            rank: small(line, "score"),
            backlinks: whole(line, "backlinks_num").unwrap_or_default(),
            referring_domains: whole(line, "domains_num").unwrap_or_default(),
            ..LinkHistoryPoint::default()
        };
        match points.last_mut() {
            Some(last) if last.month == month => *last = point,
            _ => points.push(point),
        }
    }
    points
}
