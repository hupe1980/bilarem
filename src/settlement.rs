//! One measure, one call: [`settle`] a TR for a redispatch measure, print or export the
//! trace, and [`compare`] it with the other party's values.
//!
//! `settle` does what a settlement clerk does with the rules of chapter 3: it checks the
//! rows, derives the comparison basis (window, day or `P_0`), applies the rule to every
//! quarter hour of the measure and totals the rounded values. Every quarter hour is
//! exactly the rule function's result with the same inputs; `settle` adds no rule.
//!
//! Rows and the other party's values also read from CSV ([`rows_from_csv`],
//! [`lost_energy_from_csv`]); [`Case`] is the whole input as one value.
//!
//! ```
//! use bilarem::limit::Limit;
//! use bilarem::settlement::{Plant, Row};
//! use bilarem::{Direction, Measure, Method, QuarterHour, settle};
//! use rust_decimal_macros::dec;
//!
//! // A 3 MW turbine curtailed to 600 kW for one hour. The hour before ran at 90 % of theory.
//! let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T11:00+02:00".parse()?, Direction::Negative)?;
//! let first: QuarterHour = "2026-07-14T09:00+02:00".parse()?;
//! let quarters: Vec<QuarterHour> = std::iter::successors(Some(first), |q| q.next()).take(8).collect();
//! let mut rows: Vec<Row> = quarters[..4].iter().map(|&q| Row::new(q).actual(dec!(900)).theoretical(dec!(1000))).collect();
//! for (&q, theo) in quarters[4..].iter().zip([dec!(2000), dec!(2100), dec!(3500), dec!(1000)]) {
//!     let limit = Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) };
//!     rows.push(Row::new(q).actual(dec!(600)).restricted(bilarem::Restriction::Redispatch).theoretical(theo).limit(limit));
//! }
//!
//! let s = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows)?;
//! assert_eq!(s.total_kwh(), dec!(1297.5));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod compare;
mod csv;
mod location;
mod read;

use core::fmt;
use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::Date;
use rust_decimal::Decimal;

pub use self::compare::{CLEARING_THRESHOLD_KWH, Comparison, Difference, compare};
pub use self::csv::Dialect;
pub use self::location::{Location, LocationQuarter, settle_location};
pub use self::read::{CsvProblem, lost_energy_from_csv, rows_from_csv};
use crate::error::{Chapter, Error, Result};
use crate::limit::Limit;
use crate::method::Method;
use crate::num;
use crate::result::QuarterResult;
use crate::rule_set::RuleSet;
use crate::time::{Measure, PlantKind, QuarterHour, Restriction};
use crate::{dispatchable, solar, wind};

/// The TR being settled: its kind and capacities.
///
/// ```
/// use bilarem::settlement::Plant;
/// use rust_decimal_macros::dec;
///
/// let p = Plant::wind_onshore(dec!(3000)).with_installed_kw(dec!(3200));
/// assert_eq!(p.installed_kw(), dec!(3200));
/// ```
#[doc(alias = "technische Ressource")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "RawPlant", into = "RawPlant"))]
pub struct Plant {
    kind: PlantKind,
    rated_kw: Decimal,
    installed_kw: Decimal,
    inverter_kw: Option<Decimal>,
}

impl Plant {
    /// An onshore wind TR with rated power `P_nenn`; installed capacity defaults to it.
    #[must_use]
    pub const fn wind_onshore(rated_kw: Decimal) -> Self {
        Self { kind: PlantKind::WindOnshore, rated_kw, installed_kw: rated_kw, inverter_kw: None }
    }

    /// An offshore wind TR with rated power `P_nenn`.
    #[must_use]
    pub const fn wind_offshore(rated_kw: Decimal) -> Self {
        Self { kind: PlantKind::WindOffshore, rated_kw, installed_kw: rated_kw, inverter_kw: None }
    }

    /// A solar TR: installed module power `P_inst` (also its rated power) and inverter
    /// power `P_WR`.
    #[must_use]
    pub const fn solar(installed_kw: Decimal, inverter_kw: Decimal) -> Self {
        Self { kind: PlantKind::Solar, rated_kw: installed_kw, installed_kw, inverter_kw: Some(inverter_kw) }
    }

    /// A non-fluctuating TR (hydro, biomass, CHP, storage) with rated power.
    #[must_use]
    pub const fn non_fluctuating(rated_kw: Decimal) -> Self {
        Self { kind: PlantKind::NonFluctuating, rated_kw, installed_kw: rated_kw, inverter_kw: None }
    }

    /// The installed capacity `P_inst` the flat-rate methods use, where it differs from
    /// the rated power.
    #[must_use]
    pub const fn with_installed_kw(mut self, installed_kw: Decimal) -> Self {
        self.installed_kw = installed_kw;
        self
    }

    /// The kind.
    #[must_use]
    pub const fn kind(&self) -> PlantKind {
        self.kind
    }

    /// Rated power `P_nenn`, kW: caps the exact methods, sets the 10 % threshold.
    #[must_use]
    pub const fn rated_kw(&self) -> Decimal {
        self.rated_kw
    }

    /// Installed capacity `P_inst`, kW: the flat-rate methods.
    #[must_use]
    pub const fn installed_kw(&self) -> Decimal {
        self.installed_kw
    }

    /// Inverter power `P_WR`, kW (solar).
    #[must_use]
    pub const fn inverter_kw(&self) -> Option<Decimal> {
        self.inverter_kw
    }
}

/// A plant as JSON: `installed_kw` only where it differs from `rated_kw`, `inverter_kw`
/// only for solar.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlant {
    kind: PlantKind,
    rated_kw: Decimal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    installed_kw: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inverter_kw: Option<Decimal>,
}

#[cfg(feature = "serde")]
impl TryFrom<RawPlant> for Plant {
    type Error = &'static str;

    fn try_from(r: RawPlant) -> core::result::Result<Self, Self::Error> {
        let plant = match (r.kind, r.inverter_kw) {
            (PlantKind::Solar, Some(inverter_kw)) => Self::solar(r.rated_kw, inverter_kw),
            (PlantKind::Solar, None) => return Err("a solar plant needs inverter_kw"),
            (_, Some(_)) => return Err("inverter_kw is for solar plants only"),
            (PlantKind::WindOnshore, None) => Self::wind_onshore(r.rated_kw),
            (PlantKind::WindOffshore, None) => Self::wind_offshore(r.rated_kw),
            (PlantKind::NonFluctuating, None) => Self::non_fluctuating(r.rated_kw),
        };
        match r.installed_kw {
            Some(kw) if r.kind == PlantKind::Solar && kw != r.rated_kw => {
                Err("a solar plant's installed_kw is its rated_kw")
            }
            Some(kw) => Ok(plant.with_installed_kw(kw)),
            None => Ok(plant),
        }
    }
}

#[cfg(feature = "serde")]
impl From<Plant> for RawPlant {
    fn from(p: Plant) -> Self {
        Self {
            kind: p.kind,
            rated_kw: p.rated_kw,
            installed_kw: (p.installed_kw != p.rated_kw).then_some(p.installed_kw),
            inverter_kw: p.inverter_kw,
        }
    }
}

/// Everything [`settle`] needs, as one value: the data contract's JSON shape (feature
/// `serde`).
///
/// ```json
/// {
///   "measure": {"start": "2026-07-14T10:00+02:00", "end": "2026-07-14T11:00+02:00", "direction": "negative"},
///   "plant": {"kind": "wind_onshore", "rated_kw": "3000"},
///   "method": "simplified",
///   "rows": [{"quarter": "2026-07-14T09:00+02:00", "actual_kw": "900", "theoretical_kw": "1000"}]
/// }
/// ```
///
/// Rows may also come from CSV ([`rows_from_csv`]); `rows` is then left out.
#[doc(alias = "Fall")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Case {
    /// The measure.
    pub measure: Measure,
    /// The TR.
    pub plant: Plant,
    /// The method that applies.
    pub method: Method,
    /// The rows.
    #[cfg_attr(feature = "serde", serde(default))]
    pub rows: Vec<Row>,
}

impl Case {
    /// [`settle`] this case.
    ///
    /// # Errors
    ///
    /// As [`settle`].
    pub fn settle(&self) -> Result<Settlement> {
        settle(&self.measure, &self.plant, self.method, &self.rows)
    }
}

/// One quarter hour of a TR's data, around or inside the measure.
///
/// Build it with the setters; set what you have. Outside the measure a row is a
/// candidate for the comparison basis when it carries what the method compares (measured
/// output, plus theoretical output for wind or irradiance for solar). Inside the measure
/// the method's values are required: the limit always, and the theoretical output,
/// irradiance, plan or Wind-Bin factor as the method needs.
///
/// ```
/// use bilarem::limit::Limit;
/// use bilarem::settlement::Row;
/// use rust_decimal_macros::dec;
///
/// let q = "2026-07-14T10:00+02:00".parse()?;
/// let row = Row::new(q)
///     .actual(dec!(600))
///     .theoretical(dec!(2000))
///     .limit(Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) });
/// assert!(!row.partly_measured);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Row {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// `P_ist,i`: measured mean, kW; `None` if not measured.
    pub actual_kw: Option<Decimal>,
    /// The actual value is a substitute or covers part of the quarter hour only.
    #[cfg_attr(feature = "serde", serde(default))]
    pub partly_measured: bool,
    /// Why the TR could not feed in without restriction, if it could not.
    pub restriction: Option<Restriction>,
    /// `P_theo,i`: theoretical output, kW (wind).
    pub theoretical_kw: Option<Decimal>,
    /// `G_i`: irradiance in the module plane, kW/m² (solar, exact and simplified).
    pub irradiance_kw_m2: Option<Decimal>,
    /// `P_plan,i`: planned operation, kW (non-fluctuating, exact).
    pub planned_kw: Option<Decimal>,
    /// How `P_lim,i` is determined (inside the measure).
    pub limit: Option<Limit>,
    /// `P_mbA,i`: a market-driven adjustment (fluctuating plants), with when it was
    /// reported.
    pub market: Option<Reported>,
    /// `P_bean,i`: available power after an unavailability, with when it was reported.
    pub available: Option<Reported>,
    /// `KF_Bin`: the Wind-Bin factor of this quarter hour (Wind-Bin method).
    pub wind_bin_factor: Option<Decimal>,
}

impl Row {
    /// An empty row for a quarter hour.
    #[must_use]
    pub const fn new(quarter: QuarterHour) -> Self {
        Self {
            quarter,
            actual_kw: None,
            partly_measured: false,
            restriction: None,
            theoretical_kw: None,
            irradiance_kw_m2: None,
            planned_kw: None,
            limit: None,
            market: None,
            available: None,
            wind_bin_factor: None,
        }
    }

    /// A fully measured actual mean, kW.
    #[must_use]
    pub const fn actual(mut self, kw: Decimal) -> Self {
        self.actual_kw = Some(kw);
        self
    }

    /// Mark the actual value as not fully measured (substitute value, partial interval).
    #[must_use]
    pub const fn partly_measured(mut self) -> Self {
        self.partly_measured = true;
        self
    }

    /// The TR could not feed in without restriction.
    #[must_use]
    pub const fn restricted(mut self, restriction: Restriction) -> Self {
        self.restriction = Some(restriction);
        self
    }

    /// Theoretical output, kW.
    #[must_use]
    pub const fn theoretical(mut self, kw: Decimal) -> Self {
        self.theoretical_kw = Some(kw);
        self
    }

    /// Irradiance in the module plane, kW/m².
    #[must_use]
    pub const fn irradiance(mut self, kw_m2: Decimal) -> Self {
        self.irradiance_kw_m2 = Some(kw_m2);
        self
    }

    /// Planned operation, kW.
    #[must_use]
    pub const fn planned(mut self, kw: Decimal) -> Self {
        self.planned_kw = Some(kw);
        self
    }

    /// The limit of this quarter hour.
    #[must_use]
    pub const fn limit(mut self, limit: Limit) -> Self {
        self.limit = Some(limit);
        self
    }

    /// A market-driven adjustment `P_mbA,i`, kW, reported to the grid operator at
    /// `reported_at`. It counts only if reported before the measure began.
    #[must_use]
    pub const fn market(mut self, kw: Decimal, reported_at: Timestamp) -> Self {
        self.market = Some(Reported { kw, reported_at });
        self
    }

    /// Available power `P_bean,i` after an unavailability, kW, reported at
    /// `reported_at`. It counts only if reported before the measure began.
    #[must_use]
    pub const fn available(mut self, kw: Decimal, reported_at: Timestamp) -> Self {
        self.available = Some(Reported { kw, reported_at });
        self
    }

    /// The Wind-Bin factor `KF_Bin`.
    #[must_use]
    pub const fn wind_bin_factor(mut self, factor: Decimal) -> Self {
        self.wind_bin_factor = Some(factor);
        self
    }
}

/// A value reported to the grid operator, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Reported {
    /// The value, kW.
    pub kw: Decimal,
    /// When it reached the grid operator.
    pub reported_at: Timestamp,
}

/// A market adjustment or unavailability that `settle` did not apply because it was
/// reported at or after the start of the measure: the energy stays lost energy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Ignored {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// `"market"` (`P_mbA,i`) or `"available"` (`P_bean,i`), as the [`Row`] field.
    pub field: &'static str,
    /// What was reported, and when.
    pub value: Reported,
}

/// One problem with the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Issue {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// What is wrong.
    pub kind: IssueKind,
}

/// What is wrong with a quarter hour's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum IssueKind {
    /// A quarter hour of the measure has no row.
    MissingRow,
    /// The quarter hour has more than one row.
    Duplicate,
    /// A measure row lacks a value the method needs, named as the [`Row`] field.
    MissingValue(&'static str),
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            IssueKind::MissingRow => write!(f, "{} has no row", self.quarter),
            IssueKind::Duplicate => write!(f, "{} has more than one row", self.quarter),
            IssueKind::MissingValue(field) => write!(f, "{} lacks {field}", self.quarter),
        }
    }
}

/// What the quarter hours of a settlement were compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(tag = "kind", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Basis {
    /// The wind comparison window (exact and simplified, 3.2.2.1).
    Window(wind::ComparisonWindow),
    /// The solar comparison day (exact and simplified, 3.2.4.1).
    Day(solar::ComparisonDay),
    /// `P_0` (flat-rate wind and non-fluctuating, 3.2.2.3, 3.3.2).
    LastUnrestricted(wind::LastUnrestricted),
    /// The plant-factor table (flat-rate solar, 3.2.4.3).
    PlantFactor,
    /// The planned operation of each quarter hour (non-fluctuating exact, 3.3.1).
    Plan,
    /// The Wind-Bin factor of each quarter hour (3.2.3.2).
    WindBin,
}

impl fmt::Display for Basis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window(w) => match w.correction_factor() {
                Ok(kf) => write!(f, "{w}, KF {}", kf.round_dp(6).normalize()),
                Err(_) => write!(f, "{w}"),
            },
            Self::Day(d) => write!(
                f,
                "comparison day {} ({} the measure, {} quarter hours): P_VZ,ist {} kW / G_VZ {} kW/m²",
                d.date,
                d.side,
                d.quarters.len(),
                d.actual_kw.round_dp(6).normalize(),
                d.irradiance_kw_m2.round_dp(6).normalize()
            ),
            Self::LastUnrestricted(p) => {
                write!(f, "P_0 {} kW, the quarter hour from {}", p.actual_kw.normalize(), p.quarter)
            }
            Self::PlantFactor => f.write_str("plant factor AF by UTC+1 hour and month"),
            Self::Plan => f.write_str("planned operation P_plan per quarter hour"),
            Self::WindBin => f.write_str("Wind-Bin factor KF_Bin per quarter hour"),
        }
    }
}

/// One quarter hour of a settlement.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SettledQuarter {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// The rule's result, as the rule function gives it.
    pub result: QuarterResult,
    /// What the connection cap of the grid location cut from it, kWh (BilAReM 3.4; 0
    /// unless the settlement went through [`settle_location`]).
    pub cut_kwh: Decimal,
}

impl SettledQuarter {
    /// The lost energy settled, kWh, exact: the rule's result minus the cut.
    #[must_use]
    pub fn kwh(&self) -> Decimal {
        // `settle_location` derives the cut from this very value, so it cannot overflow;
        // a hand-built `SettledQuarter` with an absurd cut saturates instead of panicking.
        self.result.kwh().saturating_sub(self.cut_kwh)
    }

    /// [`kwh`](Self::kwh) rounded with [`round_kwh`](crate::round_kwh): what is exchanged.
    #[must_use]
    pub fn rounded_kwh(&self) -> Decimal {
        num::round_kwh(self.kwh())
    }
}

/// The lost energy of one TR for one measure, with everything that decided it.
///
/// `Display` prints the trace table a clerk sends to the other party;
/// [`to_csv`](Self::to_csv) exports it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Settlement {
    plant: Plant,
    method: Method,
    measure: Measure,
    chapter: Chapter,
    basis: Basis,
    quarters: Vec<SettledQuarter>,
    total_kwh: Decimal,
    connection_kw: Option<Decimal>,
    ignored: Vec<Ignored>,
}

impl Settlement {
    /// The TR.
    #[must_use]
    pub const fn plant(&self) -> &Plant {
        &self.plant
    }

    /// The method.
    #[must_use]
    pub const fn method(&self) -> Method {
        self.method
    }

    /// The measure.
    #[must_use]
    pub const fn measure(&self) -> &Measure {
        &self.measure
    }

    /// The chapter of the method, e.g. BilAReM 3.2.2.2 for simplified wind.
    #[must_use]
    pub const fn chapter(&self) -> Chapter {
        self.chapter
    }

    /// The comparison basis.
    #[must_use]
    pub const fn basis(&self) -> &Basis {
        &self.basis
    }

    /// Every quarter hour of the measure, in order.
    #[must_use]
    pub fn quarters(&self) -> &[SettledQuarter] {
        &self.quarters
    }

    /// The total: Σ [`SettledQuarter::rounded_kwh`], as the quarter-hour series are
    /// exchanged. The unrounded values stay in [`quarters`](Self::quarters).
    #[must_use]
    pub const fn total_kwh(&self) -> Decimal {
        self.total_kwh
    }

    /// Market adjustments and unavailabilities reported too late to count, in quarter-hour
    /// order.
    #[must_use]
    pub fn ignored(&self) -> &[Ignored] {
        &self.ignored
    }

    /// The connection capacity `P_anschl` the settlement was capped at, kW, if it went
    /// through [`settle_location`].
    #[must_use]
    pub const fn connection_kw(&self) -> Option<Decimal> {
        self.connection_kw
    }

    /// The rule set.
    #[must_use]
    pub const fn rule_set(&self) -> RuleSet {
        RuleSet::BilAReM2026
    }
}

const COLUMNS: [&str; 5] = ["Quarter hour", "Binding", "kW", "P_lim kW", "kWh"];

impl fmt::Display for Settlement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.measure;
        writeln!(f, "Lost energy of one {} TR, {} ({})", self.plant.kind, self.method, self.chapter)?;
        writeln!(f, "Measure: {}", MeasureLine(m))?;
        writeln!(f, "Basis: {}", self.basis)?;
        writeln!(f, "Rule set: {}", self.rule_set())?;
        for i in &self.ignored {
            writeln!(f, "Not applied, reported after the measure began: {i}")?;
        }
        if let Some(kw) = self.connection_kw {
            writeln!(
                f,
                "Grid location: connection {} kW; the cut per quarter hour is BilAReM 3.4",
                kw.normalize()
            )?;
        }
        writeln!(f)?;
        let [time, binding, kw, limit, kwh] = COLUMNS;
        let cut = |f: &mut fmt::Formatter<'_>, v: &str| {
            if self.connection_kw.is_some() { write!(f, "  {v:>12}") } else { Ok(()) }
        };
        write!(f, "{time:<22}  {binding:<10}  {kw:>12}  {limit:>12}")?;
        cut(f, "Cut kWh")?;
        writeln!(f, "  {kwh:>12}")?;
        for q in &self.quarters {
            let r = &q.result;
            write!(
                f,
                "{:<22}  {:<10}  {:>12}  {:>12}",
                q.quarter.to_string(),
                r.binding().symbol(),
                r.bound_kw().normalize().to_string(),
                r.limit_kw().normalize().to_string(),
            )?;
            cut(f, &kwh3(q.cut_kwh))?;
            writeln!(f, "  {:>12}", kwh3(q.rounded_kwh()))?;
        }
        write!(f, "{:<22}  {:<10}  {:>12}  {:>12}", "Total", "", "", "")?;
        cut(f, "")?;
        write!(f, "  {:>12}", kwh3(self.total_kwh))
    }
}

/// `start to end, direction, n quarter hours` and the ramps, if any.
pub(crate) struct MeasureLine<'a>(pub(crate) &'a Measure);

impl fmt::Display for MeasureLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.0;
        write!(f, "{} to {}, {}, {} quarter hours", m.start(), end_label(m), m.direction(), m.len())?;
        match m.ramps() {
            (0, 0) => Ok(()),
            (before, after) => write!(f, " incl. ramps: {before} before, {after} after"),
        }
    }
}

impl fmt::Display for Ignored {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symbol = if self.field == "market" { "P_mbA" } else { "P_bean" };
        write!(f, "{symbol} {} kW in {}, reported ", self.value.kw.normalize(), self.quarter)?;
        crate::time::write_berlin(self.value.reported_at, f, ' ', true)
    }
}

/// The measure's end as a quarter-hour label; the end is exclusive.
fn end_label(m: &Measure) -> String {
    QuarterHour::new(m.end()).map_or_else(|_| m.end().to_string(), |q| q.to_string())
}

/// kWh with exactly three decimals.
pub(crate) fn kwh3(kwh: Decimal) -> String {
    let mut v = num::round_kwh(kwh);
    v.rescale(3);
    v.to_string()
}

/// Settle one TR for one measure (BilAReM 3).
///
/// **What it does**: checks that `method` exists for the plant kind; checks the rows
/// (every quarter hour of the measure present once, with the values the method needs);
/// derives the basis from the rows outside the measure; applies the rule to every
/// quarter hour; totals the rounded values.
///
/// | Method | Wind | Offshore | Solar | Non-fluctuating |
/// |---|---|---|---|---|
/// | Exact, Simplified | window, [`wind::exact`] | same | day, [`solar::exact`] | Exact only: plan, [`dispatchable::exact`] |
/// | FlatRate | `P_0`, [`wind::flat_rate`] | same | [`solar::flat_rate`] | `P_0`, [`dispatchable::flat_rate`] |
/// | WindBin | — | [`wind::exact`] with the row's `KF_Bin` | — | — |
///
/// **Basis**: the wind window from rows with an actual and a theoretical value; the solar
/// comparison day from rows with an actual value and irradiance, every other day with a
/// [`Restriction::Redispatch`] row counting as a measure day; `P_0` from rows with an
/// actual value. `P_inst` (flat-rate) is the plant's installed capacity, `P_nenn` its
/// rated power. Rows are taken in any order; a market adjustment on a non-fluctuating
/// row is ignored, as its rules have none.
///
/// **Ramps** the measure caused are settled like its instructed quarter hours: name them
/// with [`Measure::with_ramps`].
///
/// **Late reports**: a market adjustment or unavailability counts only if it reached the
/// grid operator before the measure began ([`Measure::instructed_start`]); otherwise the
/// energy stays lost energy and the value is listed in [`Settlement::ignored`]
/// (BK8-26-001-A draft, 2.5; Rahmendokument 6.1.5; both drafts). The same cut-off
/// applies in the planned-value model.
///
/// The wind and solar formulas are written for curtailment (`max{0; …}`); a positive
/// measure on a wind or solar TR settles to 0 kWh per quarter hour, as the text's clamp
/// gives.
///
/// The method is the caller's to decide, typically with [`method::check`](crate::method::check);
/// `settle` refuses only a method the plant kind does not have.
///
/// # Errors
///
/// [`Error::MethodNotAdmissible`] for a method the plant kind does not have;
/// [`Error::Rows`] with every missing row, duplicate and missing value;
/// [`Error::Negative`] for a negative capacity; the basis's errors
/// ([`Error::NoComparisonWindow`], [`Error::NoComparisonDay`],
/// [`Error::NoLastUnrestricted`]); the rule's errors ([`Error::Overflow`], …).
#[doc(alias = "Abrechnung")]
pub fn settle(measure: &Measure, plant: &Plant, method: Method, rows: &[Row]) -> Result<Settlement> {
    let chapter = chapter(plant.kind, method).map_err(|reason| Error::MethodNotAdmissible {
        method,
        date: measure.start().berlin_date(),
        reason,
        alternative: None,
    })?;
    num::non_negative(plant.rated_kw, "rated_kw")?;
    num::non_negative(plant.installed_kw, "installed_kw")?;
    let inverter_kw = plant.inverter_kw.map(|kw| num::non_negative(kw, "inverter_kw")).transpose()?;

    let by_quarter = index(measure, plant.kind, method, rows)?;
    let outside = || by_quarter.iter().filter(|(q, _)| !measure.contains(**q)).map(|(_, r)| *r);
    let basis = match (plant.kind, method) {
        (PlantKind::WindOnshore | PlantKind::WindOffshore, Method::Exact | Method::Simplified) => {
            let candidates: Vec<wind::Candidate> = outside().filter_map(wind_candidate).collect();
            Basis::Window(wind::comparison_window(&candidates, measure, plant.rated_kw)?)
        }
        (PlantKind::Solar, Method::Exact | Method::Simplified) => {
            let candidates: Vec<solar::Candidate> = outside().filter_map(solar_candidate).collect();
            let mut days: Vec<Date> = outside()
                .filter(|r| r.restriction == Some(Restriction::Redispatch))
                .map(|r| r.quarter.berlin_date())
                .collect();
            days.dedup();
            Basis::Day(solar::comparison_day(&candidates, measure, &days, plant.rated_kw)?)
        }
        (PlantKind::Solar, _) => Basis::PlantFactor,
        (_, Method::FlatRate) => {
            let candidates: Vec<wind::Candidate> = outside().filter_map(p0_candidate).collect();
            Basis::LastUnrestricted(wind::last_unrestricted(&candidates, measure)?)
        }
        (PlantKind::NonFluctuating, _) => Basis::Plan,
        (_, _) => Basis::WindBin,
    };

    let direction = measure.direction();
    let cutoff = measure.instructed_start().start();
    let uses_market = plant.kind.is_fluctuating();
    let uses_available = !(plant.kind == PlantKind::NonFluctuating && method == Method::Exact);
    let mut ignored = Vec::new();
    let mut quarters = Vec::with_capacity(measure.len());
    for quarter in measure.quarter_hours() {
        // `index` checked every measure quarter hour and value; a gap here is a bug of
        // ours, reported rather than panicking.
        let row = by_quarter.get(&quarter).ok_or_else(|| missing(quarter, IssueKind::MissingRow))?;
        let need = |value: Option<Decimal>, field| {
            value.ok_or_else(|| missing(quarter, IssueKind::MissingValue(field)))
        };
        let limit_kw =
            row.limit.ok_or_else(|| missing(quarter, IssueKind::MissingValue("limit")))?.value_kw(direction);
        let mut timely = |value: Option<Reported>, field, used: bool| {
            let value = value.filter(|_| used)?;
            if value.reported_at < cutoff {
                return Some(value.kw);
            }
            ignored.push(Ignored { quarter, field, value });
            None
        };
        let market_kw = timely(row.market, "market", uses_market);
        let available_kw = timely(row.available, "available", uses_available);
        let result = match &basis {
            Basis::Window(window) => wind::exact(&wind::ExactInputs {
                theoretical_kw: need(row.theoretical_kw, "theoretical_kw")?,
                correction: window.into(),
                market_kw,
                available_kw,
                limit_kw,
                rated_kw: plant.rated_kw,
            })?,
            Basis::WindBin => wind::exact(&wind::ExactInputs {
                theoretical_kw: need(row.theoretical_kw, "theoretical_kw")?,
                correction: wind::Correction::Bin { factor: need(row.wind_bin_factor, "wind_bin_factor")? },
                market_kw,
                available_kw,
                limit_kw,
                rated_kw: plant.rated_kw,
            })?,
            Basis::Day(day) => solar::exact(&solar::ExactInputs {
                irradiance_kw_m2: need(row.irradiance_kw_m2, "irradiance_kw_m2")?,
                reference: day.into(),
                inverter_kw: need(inverter_kw, "inverter_kw")?,
                market_kw,
                available_kw,
                limit_kw,
                rated_kw: plant.rated_kw,
            })?,
            Basis::PlantFactor => solar::flat_rate(&solar::FlatRateInputs {
                quarter,
                installed_kw: plant.installed_kw,
                inverter_kw: need(inverter_kw, "inverter_kw")?,
                market_kw,
                available_kw,
                limit_kw,
            })?,
            Basis::Plan => dispatchable::exact(need(row.planned_kw, "planned_kw")?, limit_kw, direction)?,
            Basis::LastUnrestricted(p0) if plant.kind == PlantKind::NonFluctuating => {
                dispatchable::flat_rate(p0.actual_kw, available_kw, limit_kw, direction)?
            }
            Basis::LastUnrestricted(p0) => wind::flat_rate(&wind::FlatRateInputs {
                last_unrestricted_kw: p0.actual_kw,
                installed_kw: plant.installed_kw,
                market_kw,
                available_kw,
                limit_kw,
            })?,
        };
        quarters.push(SettledQuarter { quarter, result, cut_kwh: Decimal::ZERO });
    }
    let total_kwh = num::sum(quarters.iter().map(SettledQuarter::rounded_kwh), chapter)?;
    Ok(Settlement {
        plant: *plant,
        method,
        measure: *measure,
        chapter,
        basis,
        quarters,
        total_kwh,
        connection_kw: None,
        ignored,
    })
}

fn missing(quarter: QuarterHour, kind: IssueKind) -> Error {
    Error::Rows { issues: vec![Issue { quarter, kind }] }
}

/// The method's chapter for the plant kind, or why the kind has no such method.
fn chapter(kind: PlantKind, method: Method) -> core::result::Result<Chapter, &'static str> {
    use {Method as M, PlantKind as K};
    match (kind, method) {
        (K::WindOnshore | K::WindOffshore, M::Exact) => Ok(Chapter::WIND_EXACT),
        (K::WindOnshore | K::WindOffshore, M::Simplified) => Ok(Chapter::WIND_SIMPLIFIED),
        (K::WindOnshore | K::WindOffshore, M::FlatRate) => Ok(Chapter::WIND_FLAT_RATE),
        (K::WindOffshore, M::WindBin) => Ok(Chapter::WIND_BIN),
        (K::Solar, M::Exact) => Ok(Chapter::SOLAR_EXACT),
        (K::Solar, M::Simplified) => Ok(Chapter::SOLAR_SIMPLIFIED),
        (K::Solar, M::FlatRate) => Ok(Chapter::SOLAR_FLAT_RATE),
        (K::NonFluctuating, M::Exact) => Ok(Chapter::DISPATCHABLE_EXACT),
        (K::NonFluctuating, M::FlatRate) => Ok(Chapter::DISPATCHABLE_FLAT_RATE),
        (K::WindOnshore | K::Solar | K::NonFluctuating, M::WindBin) => {
            Err("the Wind-Bin method exists only for offshore wind (3.2.3.1)")
        }
        (K::NonFluctuating, M::Simplified) => Err(
            "the simplified method exists only for wind and solar (3.2.1); non-fluctuating TRs settle by plan or P_0 (3.3)",
        ),
    }
}

/// The fields a measure row needs for the method, as [`Row`] field names.
fn needs(kind: PlantKind, method: Method) -> &'static [&'static str] {
    match (kind, method) {
        (PlantKind::Solar, Method::Exact | Method::Simplified) => &["limit", "irradiance_kw_m2"],
        (_, Method::Exact | Method::Simplified) if kind.is_fluctuating() => &["limit", "theoretical_kw"],
        (PlantKind::NonFluctuating, Method::Exact) => &["limit", "planned_kw"],
        (_, Method::WindBin) => &["limit", "theoretical_kw", "wind_bin_factor"],
        _ => &["limit"],
    }
}

fn has(row: &Row, field: &str) -> bool {
    match field {
        "limit" => row.limit.is_some(),
        "theoretical_kw" => row.theoretical_kw.is_some(),
        "irradiance_kw_m2" => row.irradiance_kw_m2.is_some(),
        "planned_kw" => row.planned_kw.is_some(),
        "wind_bin_factor" => row.wind_bin_factor.is_some(),
        _ => true,
    }
}

/// Index the rows by quarter hour and collect every problem.
fn index<'a>(
    measure: &Measure,
    kind: PlantKind,
    method: Method,
    rows: &'a [Row],
) -> Result<BTreeMap<QuarterHour, &'a Row>> {
    let mut by_quarter: BTreeMap<QuarterHour, &Row> = BTreeMap::new();
    let mut issues = Vec::new();
    for row in rows {
        if by_quarter.insert(row.quarter, row).is_some() {
            issues.push(Issue { quarter: row.quarter, kind: IssueKind::Duplicate });
        }
    }
    for quarter in measure.quarter_hours() {
        match by_quarter.get(&quarter) {
            None => issues.push(Issue { quarter, kind: IssueKind::MissingRow }),
            Some(row) => issues.extend(
                needs(kind, method)
                    .iter()
                    .filter(|field| !has(row, field))
                    .map(|&field| Issue { quarter, kind: IssueKind::MissingValue(field) }),
            ),
        }
    }
    if issues.is_empty() {
        return Ok(by_quarter);
    }
    issues.sort_by_key(|i| i.quarter);
    issues.dedup();
    Err(Error::Rows { issues })
}

fn wind_candidate(r: &Row) -> Option<wind::Candidate> {
    Some(wind::Candidate {
        quarter: r.quarter,
        actual_kw: r.actual_kw?,
        theoretical_kw: r.theoretical_kw?,
        fully_measured: !r.partly_measured,
        restriction: r.restriction,
    })
}

fn p0_candidate(r: &Row) -> Option<wind::Candidate> {
    Some(wind::Candidate {
        quarter: r.quarter,
        actual_kw: r.actual_kw?,
        theoretical_kw: Decimal::ZERO,
        fully_measured: !r.partly_measured,
        restriction: r.restriction,
    })
}

fn solar_candidate(r: &Row) -> Option<solar::Candidate> {
    Some(solar::Candidate {
        quarter: r.quarter,
        actual_kw: r.actual_kw?,
        irradiance_kw_m2: r.irradiance_kw_m2?,
        restriction: r.restriction,
    })
}
