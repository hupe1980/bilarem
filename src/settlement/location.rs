//! BilAReM 3.4 over whole settlements: every TR behind one grid location, capped per
//! quarter hour.

use core::fmt;
use std::collections::BTreeMap;

use rust_decimal::Decimal;

use super::{Issue, IssueKind, SettledQuarter, Settlement, end_label, kwh3};
use crate::error::{Chapter, Error, Result};
use crate::num;
use crate::overbuild::{self, Part};
use crate::time::{Measure, QuarterHour};

const CH: Chapter = Chapter::OVERBUILD;

/// One quarter hour of a grid location: what the connection allowed and what was cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct LocationQuarter {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// Energy fed in over the grid location, kWh (the caller's value).
    pub fed_in_kwh: Decimal,
    /// `P_anschl × ¼ h − feed-in`, at least 0, kWh.
    pub cap_kwh: Decimal,
    /// The TRs' lost energy before the cut, summed, kWh, exact.
    pub before_kwh: Decimal,
    /// What was cut over all TRs, kWh, exact (0 within the cap).
    pub cut_kwh: Decimal,
}

/// Every TR behind one grid location (Netzlokation), settled for one measure and capped at
/// the connection capacity (BilAReM 3.4).
///
/// [`trs`](Self::trs) are the TRs' settlements after the cut, in the order given: each
/// prints, exports and [`compare`](super::compare)s like any settlement, with the cut per
/// quarter hour. `Display` prints the location's own trace.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Location {
    connection_kw: Decimal,
    measure: Measure,
    trs: Vec<Settlement>,
    quarters: Vec<LocationQuarter>,
    total_kwh: Decimal,
}

impl Location {
    /// The connection capacity `P_anschl`, kW.
    #[must_use]
    pub const fn connection_kw(&self) -> Decimal {
        self.connection_kw
    }

    /// The measure.
    #[must_use]
    pub const fn measure(&self) -> &Measure {
        &self.measure
    }

    /// The TRs' settlements after the cut, in the order given.
    #[must_use]
    pub fn trs(&self) -> &[Settlement] {
        &self.trs
    }

    /// Every quarter hour of the measure, in order.
    #[must_use]
    pub fn quarters(&self) -> &[LocationQuarter] {
        &self.quarters
    }

    /// Σ of the TRs' totals after the cut, kWh.
    #[must_use]
    pub const fn total_kwh(&self) -> Decimal {
        self.total_kwh
    }
}

/// Settle every TR behind one grid location: the connection cap of BilAReM 3.4, applied
/// per quarter hour to the TRs' settlements of one measure.
///
/// **Rule**: where the TRs' lost energy in a quarter hour exceeds
/// `P_anschl × ¼ h − feed-in over the grid location`, the excess is cut pro rata to
/// installed capacity, exactly as [`overbuild::cap`] cuts. The cut is made on the exact
/// values; each TR's total is then re-taken as Σ [`SettledQuarter::rounded_kwh`].
/// `P_anschl` is the contractual or, if smaller, the actual connection capacity (3.4);
/// `fed_in` holds the energy fed in over the grid location per quarter hour of the
/// measure, kWh (values outside the measure are ignored).
///
/// ```
/// use bilarem::limit::Limit;
/// use bilarem::settlement::{Plant, Row};
/// use bilarem::{Direction, Measure, Method, settle, settle_location};
/// use rust_decimal_macros::dec;
///
/// // Two flat-rate turbines behind a 3 MW connection, curtailed to 0 for a quarter hour.
/// let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T10:15+02:00".parse()?, Direction::Negative)?;
/// let q = measure.start();
/// let rows = |p0| [
///     Row::new("2026-07-14T09:45+02:00".parse().unwrap()).actual(p0),
///     Row::new(q).limit(Limit::Request { actual_kw: dec!(0), instructed_kw: dec!(0) }),
/// ];
/// let a = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::FlatRate, &rows(dec!(2400)))?;
/// let b = settle(&measure, &Plant::wind_onshore(dec!(1000)), Method::FlatRate, &rows(dec!(800)))?;
/// assert_eq!(a.total_kwh() + b.total_kwh(), dec!(800)); // 600 + 200 kWh, over the cap
///
/// let farm = settle_location(&[a, b], dec!(3000), &[(q, dec!(0))])?;
/// assert_eq!(farm.quarters()[0].cap_kwh, dec!(750));
/// assert_eq!(farm.trs()[0].total_kwh(), dec!(562.5)); // 50 kWh cut, 3/4 of it here
/// assert_eq!(farm.trs()[1].total_kwh(), dec!(187.5));
/// assert_eq!(farm.total_kwh(), dec!(750));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::NotOneLocation`] for no settlements, a settlement of another measure (start,
/// end or direction) or one already capped; [`Error::Negative`] for a negative connection
/// capacity; [`Error::Rows`] with every measure quarter hour whose feed-in is missing or
/// given twice; the cap's [`Error::DivisionByZero`] and [`Error::Overflow`].
#[doc(alias = "Netzlokation")]
#[doc(alias = "Überbauung")]
pub fn settle_location(
    trs: &[Settlement],
    connection_kw: Decimal,
    fed_in: &[(QuarterHour, Decimal)],
) -> Result<Location> {
    let first = trs.first().ok_or(Error::NotOneLocation { index: 0, reason: "no settlement given" })?;
    let measure = first.measure;
    for (index, s) in trs.iter().enumerate() {
        if s.connection_kw.is_some() {
            return Err(Error::NotOneLocation { index, reason: "it is already capped at a grid location" });
        }
        if s.measure != measure {
            return Err(Error::NotOneLocation {
                index,
                reason: "it settles a different measure than settlement 0",
            });
        }
    }
    num::non_negative(connection_kw, "connection_kw")?;
    let fed_in = index(&measure, fed_in)?;

    let mut out: Vec<Settlement> = trs.to_vec();
    let mut quarters = Vec::with_capacity(measure.len());
    for (i, quarter) in measure.quarter_hours().enumerate() {
        let mut parts = Vec::with_capacity(out.len());
        for (index, s) in out.iter().enumerate() {
            // `settle` emits one quarter per measure quarter hour, in order.
            let q = s.quarters.get(i).filter(|q| q.quarter == quarter).ok_or(Error::NotOneLocation {
                index,
                reason: "its quarter hours do not match its measure",
            })?;
            parts.push(Part { lost_kwh: q.result.kwh(), installed_kw: s.plant.installed_kw });
        }
        let fed_in_kwh = fed_in.get(&quarter).copied().unwrap_or(Decimal::ZERO);
        let capped = overbuild::cap(&parts, connection_kw, fed_in_kwh)?;
        let mut cut_kwh = Decimal::ZERO;
        for ((s, part), after) in out.iter_mut().zip(&parts).zip(&capped.parts) {
            let cut = num::sub(part.lost_kwh, *after, CH)?;
            cut_kwh = num::add(cut_kwh, cut, CH)?;
            if let Some(q) = s.quarters.get_mut(i) {
                q.cut_kwh = cut;
            }
        }
        quarters.push(LocationQuarter {
            quarter,
            fed_in_kwh,
            cap_kwh: capped.cap_kwh,
            before_kwh: num::sum(parts.iter().map(|p| p.lost_kwh), CH)?,
            cut_kwh,
        });
    }
    for s in &mut out {
        s.connection_kw = Some(connection_kw);
        s.total_kwh = num::sum(s.quarters.iter().map(SettledQuarter::rounded_kwh), CH)?;
    }
    let total_kwh = num::sum(out.iter().map(|s| s.total_kwh), CH)?;
    Ok(Location { connection_kw, measure, trs: out, quarters, total_kwh })
}

/// The feed-in per measure quarter hour, or every gap and duplicate.
fn index(measure: &Measure, fed_in: &[(QuarterHour, Decimal)]) -> Result<BTreeMap<QuarterHour, Decimal>> {
    let mut by_quarter = BTreeMap::new();
    let mut issues = Vec::new();
    for &(quarter, kwh) in fed_in.iter().filter(|(q, _)| measure.contains(*q)) {
        if by_quarter.insert(quarter, kwh).is_some() {
            issues.push(Issue { quarter, kind: IssueKind::Duplicate });
        }
    }
    issues.extend(
        measure
            .quarter_hours()
            .filter(|q| !by_quarter.contains_key(q))
            .map(|quarter| Issue { quarter, kind: IssueKind::MissingValue("fed_in_kwh") }),
    );
    if issues.is_empty() {
        return Ok(by_quarter);
    }
    issues.sort_by_key(|i| i.quarter);
    issues.dedup();
    Err(Error::Rows { issues })
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.measure;
        writeln!(
            f,
            "Lost energy of {} TR{} behind one grid location, connection {} kW ({CH})",
            self.trs.len(),
            if self.trs.len() == 1 { "" } else { "s" },
            self.connection_kw.normalize()
        )?;
        writeln!(
            f,
            "Measure: {} to {}, {}, {} quarter hours",
            m.start(),
            end_label(m),
            m.direction(),
            m.len()
        )?;
        for (i, s) in self.trs.iter().enumerate() {
            // The total `settle` gave before the cut; it summed without overflow then.
            let before =
                num::sum(s.quarters.iter().map(|q| q.result.rounded_kwh()), CH).map_err(|_| fmt::Error)?;
            writeln!(
                f,
                "TR {}: {}, {} kW installed, {}: {} kWh before the cut, {} kWh after",
                i.saturating_add(1),
                s.plant.kind,
                s.plant.installed_kw.normalize(),
                s.method,
                kwh3(before),
                kwh3(s.total_kwh)
            )?;
        }
        writeln!(f)?;
        writeln!(
            f,
            "{:<22}  {:>12}  {:>12}  {:>12}  {:>12}",
            "Quarter hour", "Fed in kWh", "Cap kWh", "Before kWh", "Cut kWh"
        )?;
        for q in &self.quarters {
            writeln!(
                f,
                "{:<22}  {:>12}  {:>12}  {:>12}  {:>12}",
                q.quarter.to_string(),
                kwh3(q.fed_in_kwh),
                kwh3(q.cap_kwh),
                kwh3(q.before_kwh),
                kwh3(q.cut_kwh)
            )?;
        }
        write!(f, "Total after the cut: {} kWh", kwh3(self.total_kwh))
    }
}
