//! Ahrefs and Semrush as sources of the research modules (Site Explorer, Keyword Explorer,
//! backlinks and gap), beside DataForSEO.
//!
//! A module asks a report of the source the page chose ([`DataSource`]). For Ahrefs and Semrush
//! it builds a [`UnitQuestion`]: one request, or two kept together as one answer (Ahrefs'
//! overview is its numbers and its position bands). The question is paid like any other
//! ([`crate::fetch`]), priced in API units at the user's price of 1,000 units, and its answer is
//! kept on this copy only: Ahrefs and Semrush license their data for the subscriber's own use,
//! so it never syncs, never goes through the gateway's shared cache and is never given to an
//! assistant. Reports, snapshots and metric history stay on DataForSEO.

use octopuson_dataforseo::query::ListQuery;
use octopuson_platform::CacheClass;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppError;
use crate::fetch::{Paid, Reply, Route};

/// Which source a research report is asked of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DataSource {
    /// DataForSEO, on the own key or credits.
    #[default]
    Dataforseo,
    /// Ahrefs, on the own key (credits once the gateway may resell it).
    Ahrefs,
    /// Semrush, on the own key (credits once the gateway may resell it).
    Semrush,
}

impl DataSource {
    /// The source id (`sources.rs`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Dataforseo => octopuson_dataforseo::ID,
            Self::Ahrefs => octopuson_ahrefs::ID,
            Self::Semrush => octopuson_semrush::ID,
        }
    }

    /// Its name, for people.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dataforseo => "DataForSEO",
            Self::Ahrefs => "Ahrefs",
            Self::Semrush => "Semrush",
        }
    }

    /// The error of a report this source does not give.
    pub fn unsupported(self) -> AppError {
        AppError::Unsupported(format!(
            "{}: this report comes from DataForSEO only",
            self.name()
        ))
    }
}

/// One request of a question to Ahrefs or Semrush.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// An Ahrefs report with its task and the units it is expected to spend.
    Ahrefs {
        /// The report.
        report: octopuson_ahrefs::Report,
        /// Its query.
        task: Value,
        /// Units expected (charged when Ahrefs does not say).
        units: u64,
    },
    /// A Semrush report with its task.
    Semrush {
        /// The report.
        report: octopuson_semrush::Report,
        /// Its query.
        task: Value,
    },
}

impl Part {
    /// An Ahrefs part costing `rows` rows of `report`, with columns only filtered or sorted by;
    /// nothing for Ahrefs' free test targets and keywords.
    pub fn ahrefs(
        report: octopuson_ahrefs::Report,
        task: Value,
        rows: u32,
        extra: &[octopuson_ahrefs::Column],
    ) -> Self {
        let text = |field: &str| task.get(field).and_then(Value::as_str).map(str::to_owned);
        let free = text("target").is_some_and(|target| octopuson_ahrefs::is_free_target(&target))
            || text("keywords")
                .or_else(|| text("keyword"))
                .is_some_and(|keywords| {
                    let keywords: Vec<String> = keywords.split(',').map(str::to_owned).collect();
                    octopuson_ahrefs::is_free_keywords(&keywords)
                });
        Self::Ahrefs {
            units: if free { 0 } else { report.units(rows, extra) },
            report,
            task,
        }
    }

    /// A Semrush part.
    pub const fn semrush(report: octopuson_semrush::Report, task: Value) -> Self {
        Self::Semrush { report, task }
    }

    fn endpoint(&self) -> &'static str {
        match self {
            Self::Ahrefs { report, .. } => report.endpoint,
            Self::Semrush { report, .. } => report.kind,
        }
    }

    fn task(&self) -> &Value {
        match self {
            Self::Ahrefs { task, .. } | Self::Semrush { task, .. } => task,
        }
    }

    /// Units it is expected to spend at most.
    fn units(&self) -> u64 {
        match self {
            Self::Ahrefs { units, .. } => *units,
            Self::Semrush { report, task } => {
                report.units_for(octopuson_semrush::query::lines_asked(task))
            }
        }
    }
}

/// A question to Ahrefs or Semrush: its parts, asked and kept together.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitQuestion {
    /// The source.
    pub source: DataSource,
    /// The requests, one answer element each.
    pub parts: Vec<Part>,
}

impl UnitQuestion {
    /// A question of one request.
    pub fn one(source: DataSource, part: Part) -> Self {
        Self {
            source,
            parts: vec![part],
        }
    }

    /// Units it is expected to spend at most.
    pub fn units(&self) -> u64 {
        self.parts.iter().map(Part::units).sum()
    }

    /// The paid question: kept under the first part's endpoint and every part's task, priced at
    /// `usd_per_thousand` for 1,000 units, never synced.
    pub fn paid(
        &self,
        module: &'static str,
        class: CacheClass,
        project_id: Option<i64>,
        usd_per_thousand: f64,
    ) -> Paid<'static> {
        let task = match self.parts.as_slice() {
            [part] => part.task().clone(),
            parts => Value::Array(parts.iter().map(|part| part.task().clone()).collect()),
        };
        Paid {
            module,
            provider: self.source.id(),
            endpoint: self.parts.first().map_or("", Part::endpoint),
            class,
            project_id,
            task,
            estimate_usd: octopuson_ahrefs::units_usd(self.units(), usd_per_thousand),
            travels: false,
        }
    }

    /// Asks every part and returns the answers, one result element each, with what they cost at
    /// `usd_per_thousand`.
    ///
    /// # Errors
    /// [`AppError::NoSource`] without the key, or what the source answers.
    pub fn ask(&self, route: &Route<'_>, usd_per_thousand: f64) -> Result<Reply, AppError> {
        let mut result = Vec::with_capacity(self.parts.len());
        let mut cost_usd = 0.0;
        let mut charged_usd: Option<f64> = None;
        let mut charge = |charged: Option<f64>| {
            if let Some(charged) = charged {
                charged_usd = Some(charged_usd.unwrap_or(0.0) + charged);
            }
        };
        for part in &self.parts {
            match part {
                Part::Ahrefs {
                    report,
                    task,
                    units,
                } => {
                    let key = route.key(octopuson_ahrefs::SECRET)?;
                    let client = octopuson_ahrefs::Client::new(route.transport, &key)?;
                    let answer = client.get(report.endpoint, task)?;
                    cost_usd += octopuson_ahrefs::units_usd(
                        answer.units.unwrap_or(*units),
                        usd_per_thousand,
                    );
                    charge(answer.charged_usd);
                    result.push(answer.value);
                }
                Part::Semrush { report, task } => {
                    let key = route.key(octopuson_semrush::SECRET)?;
                    let client = octopuson_semrush::Client::new(route.transport, &key)?;
                    let answer = client.get(task)?;
                    cost_usd +=
                        octopuson_semrush::units_usd(answer.units(report), usd_per_thousand);
                    charge(answer.charged_usd);
                    result.push(answer.value);
                }
            }
        }
        Ok(Reply {
            result,
            cost_usd,
            charged_usd,
        })
    }
}

impl crate::Workspace {
    /// What 1,000 API units of a source cost now (the user's price or the default).
    ///
    /// # Errors
    /// Settings errors.
    pub fn units_price(&self, source: DataSource) -> Result<f64, AppError> {
        Ok(self.settings()?.unit_price(source.id()).unwrap_or(0.0))
    }
}

/// Writes a list report's filters and order into an Ahrefs task; returns the columns only
/// filtered or sorted by, which Ahrefs charges for.
///
/// # Errors
/// [`AppError::Invalid`] for a query on a report that is not filtered, or one Ahrefs cannot
/// take.
pub fn ahrefs_query(
    task: &mut Value,
    query: Option<&ListQuery>,
    fields: Option<&[octopuson_ahrefs::query::FieldSpec]>,
) -> Result<Vec<octopuson_ahrefs::Column>, AppError> {
    let Some(query) = query.filter(|query| !query.is_empty()) else {
        return Ok(Vec::new());
    };
    let fields =
        fields.ok_or_else(|| AppError::Invalid("query: this report is not filtered".to_owned()))?;
    octopuson_ahrefs::query::apply(task, query, fields)?;
    Ok(octopuson_ahrefs::query::columns_of(query, fields))
}

/// Writes a list report's filters, order and offset into a Semrush task.
///
/// # Errors
/// [`AppError::Invalid`] for a query on a report that is not filtered, or one Semrush cannot
/// take.
pub fn semrush_query(
    task: &mut Value,
    query: Option<&ListQuery>,
    fields: Option<&[octopuson_semrush::query::FieldSpec]>,
) -> Result<(), AppError> {
    let Some(query) = query.filter(|query| !query.is_empty()) else {
        return Ok(());
    };
    let fields =
        fields.ok_or_else(|| AppError::Invalid("query: this report is not filtered".to_owned()))?;
    octopuson_semrush::query::apply(task, query, fields)?;
    Ok(())
}

/// The element of a kept answer of two parts, as a result list of one (empty when missing).
pub fn part_of(result: &[Value], index: usize) -> &[Value] {
    result.get(index..=index).unwrap_or(&[])
}
