//! The keyword gap from Semrush's Domain vs. Domain report: every keyword the site or up to four
//! competitors rank for, with each one's position, in one request.

use std::collections::BTreeMap;

use octopuson_dataforseo::Market;
use octopuson_dataforseo::gap::{GAP_GROUPS, GapMatrix, MatrixKeyword, Ranking, gap_groups};
use octopuson_dataforseo::target_domain;
use serde_json::{Value, json};

use crate::{Report, SemrushError, database_of, line_limit, lines, position, real, small, whole};

/// Most domains compared at once, the site's included.
pub const MAX_DOMAINS: usize = 5;

/// Keywords of up to five domains with each one's position.
pub const DOMAINS: Report = Report {
    kind: "domain_domains",
    columns: &["Ph", "P0", "P1", "P2", "P3", "P4", "Nq", "Cp", "Kd"],
    units: 80,
    per_request: false,
};

/// The domains of a gap, the site's first, without repeats.
fn domains_of(own: &str, competitors: &[String]) -> Result<Vec<String>, SemrushError> {
    let own = target_domain(own);
    if own.is_empty() {
        return Err(SemrushError::Config("the domain is empty".to_owned()));
    }
    let mut domains = vec![own];
    for competitor in competitors {
        let domain = target_domain(competitor);
        if !domain.is_empty() && !domains.contains(&domain) {
            domains.push(domain);
        }
    }
    if domains.len() < 2 {
        return Err(SemrushError::Config(
            "add at least one competitor".to_owned(),
        ));
    }
    if domains.len() > MAX_DOMAINS {
        return Err(SemrushError::Config(format!(
            "at most {} competitors at once",
            MAX_DOMAINS - 1
        )));
    }
    Ok(domains)
}

/// The columns asked for `count` domains: one position column each.
fn columns_for(count: usize) -> String {
    DOMAINS
        .columns
        .iter()
        .filter(|code| {
            code.strip_prefix('P')
                .and_then(|index| index.parse::<usize>().ok())
                .is_none_or(|index| index < count)
        })
        .copied()
        .collect::<Vec<_>>()
        .join(",")
}

/// The task of every keyword `own` or `competitors` rank for, most searched first (`limit`
/// lines).
///
/// # Errors
/// [`SemrushError::Config`] for an empty domain, no or too many competitors, or a country
/// without a database.
pub fn matrix_task(
    own: &str,
    competitors: &[String],
    market: &Market,
    limit: u32,
) -> Result<Value, SemrushError> {
    let domains = domains_of(own, competitors)?;
    let mut spec: Vec<String> = Vec::new();
    for (index, domain) in domains.iter().enumerate() {
        spec.push(if index == 0 { "*" } else { "+" }.to_owned());
        spec.push("or".to_owned());
        spec.push(domain.clone());
    }
    let mut task = DOMAINS.task();
    task["export_columns"] = json!(columns_for(domains.len()));
    task["domains"] = json!(spec.join("|"));
    task["database"] = json!(database_of(&market.country)?);
    task["display_limit"] = json!(line_limit(limit));
    task["display_sort"] = json!("nq_desc");
    Ok(task)
}

/// The domains a `matrix_task` compares, the site's first.
///
/// # Errors
/// As [`matrix_task`].
pub fn matrix_domains(own: &str, competitors: &[String]) -> Result<Vec<String>, SemrushError> {
    domains_of(own, competitors)
}

/// Reads a `domain_domains` answer into the gap of `own` and `competitors`, with each keyword's
/// groups (shared, missing, weak, strong, untapped, unique).
pub fn matrix_from_result(
    own: &str,
    competitors: &[String],
    result: &[Value],
    limit: u32,
) -> GapMatrix {
    let domains = domains_of(own, competitors).unwrap_or_else(|_| vec![target_domain(own)]);
    let mut counts: BTreeMap<String, usize> = GAP_GROUPS
        .iter()
        .map(|group| ((*group).to_owned(), 0))
        .collect();
    let mut keywords_per_domain = vec![0; domains.len()];
    let mut keywords: Vec<MatrixKeyword> = Vec::new();
    for line in lines(result) {
        let Some(keyword) = crate::text(line, "Ph") else {
            continue;
        };
        let rankings: Vec<Option<Ranking>> = domains
            .iter()
            .enumerate()
            .map(|(index, domain)| {
                position(line, &format!("P{index}")).map(|position| Ranking {
                    domain: domain.clone(),
                    position: Some(position),
                    url: None,
                    traffic: 0.0,
                })
            })
            .collect();
        for (index, ranking) in rankings.iter().enumerate() {
            if ranking.is_some() {
                keywords_per_domain[index] += 1;
            }
        }
        let place =
            |ranking: &Option<Ranking>| ranking.as_ref().and_then(|ranking| ranking.position);
        let theirs: Vec<Option<u32>> = rankings.iter().skip(1).map(place).collect();
        let groups = gap_groups(rankings.first().and_then(place), &theirs);
        for group in &groups {
            *counts.entry(group.clone()).or_default() += 1;
        }
        keywords.push(MatrixKeyword {
            keyword,
            volume: whole(line, "Nq"),
            difficulty: small(line, "Kd"),
            cpc: real(line, "Cp"),
            intent: None,
            rankings,
            groups,
        });
    }
    GapMatrix {
        own: domains[0].clone(),
        competitors: domains[1..].to_vec(),
        rows_per_domain: limit,
        keywords_per_domain,
        counts,
        keywords,
    }
}
