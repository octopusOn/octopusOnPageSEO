//! Backlinks: a site's link profile and authority (OA), its backlinks (live, new, lost, broken),
//! referring domains, anchors, most linked pages, links won and lost month by month, and the
//! authority of many sites at once.
//!
//! Reports go through `backlinks_estimate`, `get_backlinks` and `fetch_backlinks` with a
//! `report` argument, like the other paid modules.

use octopuson_dataforseo::Client;
use octopuson_dataforseo::backlinks::{self as api, BacklinkQuery, LinkStatus};
use octopuson_dataforseo::query::{BACKLINK_FIELDS, FieldSpec, ListQuery, REFERRING_DOMAIN_FIELDS};
use octopuson_platform::CacheClass;
use serde::Deserialize;
use serde_json::Value;

use crate::fetch::{Estimate, Fetched, Paid};
use crate::router::{Context, Router};
use crate::unit_sources::{DataSource, Part, UnitQuestion, ahrefs_query, part_of, semrush_query};
use crate::{AppError, Workspace};

/// Module id, in spending records.
const MODULE: &str = "backlinks";

/// Rows a list report returns unless asked otherwise.
const DEFAULT_ROWS: u32 = 100;

/// Months of links won and lost.
const NEW_LOST_MONTHS: u32 = 12;

/// A backlink report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Report {
    /// The link profile and authority.
    #[default]
    Summary,
    /// Backlinks (live, new, lost or broken).
    Backlinks,
    /// Domains linking.
    ReferringDomains,
    /// Anchor texts.
    Anchors,
    /// The target's pages by links.
    Pages,
    /// Links won and lost per month.
    NewLost,
    /// The authority of several sites.
    Bulk,
    /// The link profile month by month since 2019.
    History,
    /// Each linking site judged by the toxic-link rules, the riskiest first.
    Audit,
}

#[derive(Debug, Deserialize)]
struct Ask {
    project_id: i64,
    #[serde(default)]
    report: Report,
    /// A domain or page other than the project's.
    #[serde(default)]
    target: Option<String>,
    /// Rows of a list report (10–1000).
    #[serde(default)]
    limit: Option<u32>,
    /// Which backlinks (backlink report).
    #[serde(default)]
    status: LinkStatus,
    /// Only links passing authority (backlink report).
    #[serde(default)]
    dofollow_only: bool,
    /// The best link of each site only (backlink report).
    #[serde(default)]
    one_per_domain: bool,
    /// Sites to rank (bulk report); the project's domain and competitors when empty.
    #[serde(default)]
    targets: Vec<String>,
    /// Filters, order and the first row of a list report, asked of the source.
    #[serde(default)]
    query: Option<ListQuery>,
    /// Pay for fresh data even while the kept answer is fresh.
    #[serde(default)]
    force: bool,
    /// The source asked: DataForSEO, Ahrefs or Semrush.
    #[serde(default)]
    provider: DataSource,
}

impl Report {
    /// The fields a list report filters and sorts by on DataForSEO's side.
    fn fields(self) -> Option<&'static [FieldSpec]> {
        match self {
            Self::Backlinks => Some(BACKLINK_FIELDS),
            Self::ReferringDomains => Some(REFERRING_DOMAIN_FIELDS),
            _ => None,
        }
    }
}

struct Question {
    report: Report,
    target: String,
    paid: Paid<'static>,
    source: DataSource,
    /// The question to Ahrefs or Semrush, with the price of 1,000 units.
    unit: Option<(UnitQuestion, f64)>,
}

#[allow(clippy::too_many_lines)] // one arm per report
fn question(workspace: &Workspace, ask: &Ask) -> Result<Question, AppError> {
    let project = workspace.store()?.project(ask.project_id)?;
    let target = api::target(
        ask.target
            .as_deref()
            .map(str::trim)
            .filter(|target| !target.is_empty())
            .unwrap_or(&project.domain),
    )?;
    let rows = octopuson_dataforseo::site::rows(ask.limit.unwrap_or(DEFAULT_ROWS));
    if ask.provider != DataSource::Dataforseo {
        let unit = unit_question(ask, &target, rows)?;
        let price = workspace.units_price(ask.provider)?;
        return Ok(Question {
            report: ask.report,
            paid: unit.paid(MODULE, CacheClass::Backlinks, Some(ask.project_id), price),
            target,
            source: ask.provider,
            unit: Some((unit, price)),
        });
    }
    let (endpoint, mut task, estimate_usd) = match ask.report {
        Report::Summary => (api::SUMMARY, api::summary_task(&target)?, api::estimate(1)),
        Report::Backlinks => {
            let query = BacklinkQuery {
                status: ask.status,
                dofollow_only: ask.dofollow_only,
                one_per_domain: ask.one_per_domain,
            };
            (
                api::BACKLINKS,
                api::backlinks_task(&target, query, rows)?,
                api::estimate(rows),
            )
        }
        Report::ReferringDomains => (
            api::REFERRING_DOMAINS,
            api::referring_domains_task(&target, rows)?,
            api::estimate(rows),
        ),
        Report::Anchors => (
            api::ANCHORS,
            api::anchors_task(&target, rows)?,
            api::estimate(rows),
        ),
        Report::Pages => (
            api::DOMAIN_PAGES,
            api::pages_task(&target, rows)?,
            api::estimate(rows),
        ),
        Report::NewLost => (
            api::NEW_LOST,
            api::new_lost_task(&target)?,
            api::estimate(NEW_LOST_MONTHS),
        ),
        Report::Audit => {
            let rows = octopuson_dataforseo::site::rows(ask.limit.unwrap_or(api::AUDIT_ROWS));
            (
                api::BACKLINKS,
                api::audit_task(&target, rows)?,
                api::estimate(rows),
            )
        }
        Report::History => {
            let (year, month) = crate::this_month();
            (
                api::HISTORY,
                api::history_task(&target, api::HISTORY_START)?,
                api::estimate(api::history_months(year, month)),
            )
        }
        Report::Bulk => {
            let targets = if ask.targets.is_empty() {
                let mut targets = vec![project.domain.clone()];
                targets.extend(project.competitors.iter().cloned());
                targets
            } else {
                ask.targets.clone()
            };
            let task = api::bulk_ranks_task(&targets)?;
            let count = task["targets"]
                .as_array()
                .map_or(0, Vec::len)
                .try_into()
                .unwrap_or(u32::MAX);
            (api::BULK_RANKS, task, api::estimate(count))
        }
    };
    let travels = super::queried(&mut task, ask.query.as_ref(), ask.report.fields())?;
    Ok(Question {
        report: ask.report,
        target,
        source: DataSource::Dataforseo,
        unit: None,
        paid: Paid {
            travels,
            module: MODULE,
            provider: octopuson_dataforseo::ID,
            endpoint,
            class: CacheClass::Backlinks,
            project_id: Some(ask.project_id),
            task,
            estimate_usd,
        },
    })
}

/// The question of a report to Ahrefs or Semrush.
#[allow(clippy::too_many_lines)] // one arm per report
fn unit_question(ask: &Ask, target: &str, rows: u32) -> Result<UnitQuestion, AppError> {
    use octopuson_ahrefs::backlinks as ahrefs;
    use octopuson_semrush::backlinks as semrush;
    let source = ask.provider;
    let query = ask.query.as_ref();
    if ask.report.fields().is_none() && query.is_some_and(|query| !query.is_empty()) {
        return Err(AppError::Invalid(
            "query: this report is not filtered".to_owned(),
        ));
    }
    let links = BacklinkQuery {
        status: ask.status,
        dofollow_only: ask.dofollow_only,
        one_per_domain: ask.one_per_domain,
    };
    let (year, month) = crate::this_month();
    let months = api::history_months(year, month);
    Ok(match (source, ask.report) {
        (DataSource::Ahrefs, Report::Summary) => UnitQuestion {
            source,
            parts: vec![
                Part::ahrefs(ahrefs::STATS, ahrefs::stats_task(target)?, 1, &[]),
                Part::ahrefs(ahrefs::RATING, ahrefs::rating_task(target)?, 1, &[]),
            ],
        },
        (DataSource::Ahrefs, Report::Backlinks) => {
            let mut task = ahrefs::backlinks_task(target, links, rows)?;
            let extra = ahrefs_query(
                &mut task,
                query,
                Some(octopuson_ahrefs::query::BACKLINK_FIELDS),
            )?;
            UnitQuestion::one(source, Part::ahrefs(ahrefs::BACKLINKS, task, rows, &extra))
        }
        (DataSource::Ahrefs, Report::ReferringDomains) => {
            let mut task = ahrefs::referring_domains_task(target, rows)?;
            let extra = ahrefs_query(
                &mut task,
                query,
                Some(octopuson_ahrefs::query::REFERRING_DOMAIN_FIELDS),
            )?;
            UnitQuestion::one(
                source,
                Part::ahrefs(ahrefs::REFERRING_DOMAINS, task, rows, &extra),
            )
        }
        (DataSource::Ahrefs, Report::Anchors) => UnitQuestion::one(
            source,
            Part::ahrefs(
                ahrefs::ANCHORS,
                ahrefs::anchors_task(target, rows)?,
                rows,
                &[],
            ),
        ),
        (DataSource::Ahrefs, Report::History) => UnitQuestion {
            source,
            parts: vec![
                Part::ahrefs(
                    ahrefs::REFERRING_HISTORY,
                    ahrefs::referring_history_task(target, api::HISTORY_START)?,
                    months,
                    &[],
                ),
                Part::ahrefs(
                    ahrefs::RATING_HISTORY,
                    ahrefs::rating_history_task(target, api::HISTORY_START)?,
                    months,
                    &[],
                ),
            ],
        },
        (DataSource::Semrush, Report::Summary) => UnitQuestion::one(
            source,
            Part::semrush(semrush::OVERVIEW, semrush::summary_task(target)?),
        ),
        (DataSource::Semrush, Report::Backlinks) => {
            let mut task = semrush::backlinks_task(target, links, rows)?;
            semrush_query(
                &mut task,
                query,
                Some(octopuson_semrush::query::BACKLINK_FIELDS),
            )?;
            UnitQuestion::one(source, Part::semrush(semrush::BACKLINKS, task))
        }
        (DataSource::Semrush, Report::ReferringDomains) => {
            let mut task = semrush::referring_domains_task(target, rows)?;
            semrush_query(
                &mut task,
                query,
                Some(octopuson_semrush::query::REFERRING_DOMAIN_FIELDS),
            )?;
            UnitQuestion::one(source, Part::semrush(semrush::REFERRING_DOMAINS, task))
        }
        (DataSource::Semrush, Report::Anchors) => UnitQuestion::one(
            source,
            Part::semrush(semrush::ANCHORS, semrush::anchors_task(target, rows)?),
        ),
        (DataSource::Semrush, Report::History) => UnitQuestion::one(
            source,
            Part::semrush(semrush::HISTORY, semrush::history_task(target, months)?),
        ),
        _ => return Err(source.unsupported()),
    })
}

/// A report of Ahrefs or Semrush read from a result list, as pages get it.
fn read_unit(source: DataSource, report: Report, target: &str, result: &[Value]) -> Value {
    use octopuson_ahrefs::backlinks as ahrefs;
    use octopuson_semrush::backlinks as semrush;
    let value = match (source, report) {
        (DataSource::Ahrefs, Report::Summary) => serde_json::to_value(
            ahrefs::summary_from_results(target, part_of(result, 0), part_of(result, 1)),
        ),
        (DataSource::Ahrefs, Report::Backlinks) => {
            serde_json::to_value(ahrefs::backlinks_from_result(result))
        }
        (DataSource::Ahrefs, Report::ReferringDomains) => {
            serde_json::to_value(ahrefs::referring_domains_from_result(result))
        }
        (DataSource::Ahrefs, Report::Anchors) => {
            serde_json::to_value(ahrefs::anchors_from_result(result))
        }
        (DataSource::Ahrefs, Report::History) => serde_json::to_value(
            ahrefs::history_from_results(part_of(result, 0), part_of(result, 1)),
        ),
        (DataSource::Semrush, Report::Summary) => {
            serde_json::to_value(semrush::summary_from_result(target, result))
        }
        (DataSource::Semrush, Report::Backlinks) => {
            serde_json::to_value(semrush::backlinks_from_result(result))
        }
        (DataSource::Semrush, Report::ReferringDomains) => {
            serde_json::to_value(semrush::referring_domains_from_result(result))
        }
        (DataSource::Semrush, Report::Anchors) => {
            serde_json::to_value(semrush::anchors_from_result(result))
        }
        (DataSource::Semrush, Report::History) => {
            serde_json::to_value(semrush::history_from_result(result))
        }
        _ => Ok(Value::Null),
    };
    value.unwrap_or(Value::Null)
}

/// The report read from a result list, as pages get it.
fn read(source: DataSource, report: Report, target: &str, result: &[Value]) -> Value {
    if source != DataSource::Dataforseo {
        return read_unit(source, report, target, result);
    }
    let value = match report {
        Report::Summary => serde_json::to_value(api::summary_from_result(result)),
        Report::Backlinks => serde_json::to_value(api::backlinks_from_result(result)),
        Report::ReferringDomains => {
            serde_json::to_value(api::referring_domains_from_result(result))
        }
        Report::Anchors => serde_json::to_value(api::anchors_from_result(result)),
        Report::Pages => serde_json::to_value(api::pages_from_result(result)),
        Report::NewLost => serde_json::to_value(api::new_lost_from_result(result)),
        Report::Bulk => serde_json::to_value(api::bulk_ranks_from_result(result)),
        Report::History => serde_json::to_value(api::history_from_result(result)),
        Report::Audit => serde_json::to_value(octopuson_dataforseo::link_audit::assess(
            &api::backlinks_from_result(result),
        )),
    };
    value.unwrap_or(Value::Null)
}

fn backlinks_estimate(context: &Context<'_>, ask: Ask) -> Result<Estimate, AppError> {
    let question = question(context.workspace, &ask)?;
    context.workspace.estimate(&question.paid)
}

fn get_backlinks(context: &Context<'_>, ask: Ask) -> Result<Option<Fetched<Value>>, AppError> {
    let question = question(context.workspace, &ask)?;
    let (source, report, target) = (question.source, question.report, question.target.clone());
    context.workspace.kept(&question.paid, |result| {
        read(source, report, &target, result)
    })
}

fn fetch_backlinks(context: &Context<'_>, ask: Ask) -> Result<Fetched<Value>, AppError> {
    let Question {
        report,
        target,
        paid,
        source,
        unit,
    } = question(context.workspace, &ask)?;
    let fetched = context.workspace.fetch(
        &paid,
        ask.force,
        |route| {
            if let Some((unit, price)) = &unit {
                return unit.ask(route, *price);
            }
            let credentials = route.key(octopuson_dataforseo::SECRET)?;
            let client = Client::new(route.transport, &credentials)?;
            Ok(client.post(paid.endpoint, &paid.task)?.into())
        },
        |result| read(source, report, &target, result),
    )?;
    // Ahrefs' and Semrush's numbers are not kept beyond their answers (their licences).
    if report == Report::Summary && source == DataSource::Dataforseo {
        super::history::note_links(context.workspace, ask.project_id, &target, &fetched);
    }
    Ok(fetched)
}

/// Adds the commands.
pub fn register(router: &mut Router) {
    router.add("backlinks_estimate", backlinks_estimate);
    router.add("get_backlinks", get_backlinks);
    router.add("fetch_backlinks", fetch_backlinks);
}
