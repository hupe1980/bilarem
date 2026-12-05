//! Reconciliation: our settlement against the other party's quarter-hour values.

use core::fmt;
use std::collections::BTreeMap;

use rust_decimal::Decimal;

use super::{Settlement, kwh3};
use crate::error::{Chapter, Error, Result};
use crate::num;
use crate::result::Binding;
use crate::time::QuarterHour;

const CH: Chapter = Chapter::RECONCILIATION;

/// The clearing threshold, kWh: a clearing (rejecting the values sent with a
/// counter-proposal) "sollte" be started only when "der Unterschied in der Ausfallarbeit
/// je TR und Maßnahme mindestens 100 kWh" is (Rahmendokument zur Umsetzung des
/// Redispatch 2.0, 6.1.5, consultation draft of 06.11.2026).
#[doc(alias = "Clearinggrenze")]
pub const CLEARING_THRESHOLD_KWH: Decimal = Decimal::ONE_HUNDRED;

/// One quarter hour on which the two sides differ after rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Difference {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// Our lost energy, kWh, rounded.
    pub ours_kwh: Decimal,
    /// Theirs, kWh, rounded the same way.
    pub theirs_kwh: Decimal,
    /// `theirs − ours`, kWh.
    pub difference_kwh: Decimal,
    /// Our binding term: where to look first.
    pub binding: Binding,
}

/// Where two settlements of the same measure differ.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Comparison {
    /// Quarter hours on both sides with different values.
    pub differences: Vec<Difference>,
    /// Our quarter hours they did not send.
    pub missing_theirs: Vec<QuarterHour>,
    /// Their quarter hours outside our settlement, with their rounded kWh.
    pub missing_ours: Vec<(QuarterHour, Decimal)>,
    /// Our total, kWh.
    pub ours_total_kwh: Decimal,
    /// Their total over every value they sent, kWh, rounded per quarter hour.
    pub theirs_total_kwh: Decimal,
    /// `theirs − ours` over both totals, kWh.
    pub total_difference_kwh: Decimal,
}

impl Comparison {
    /// No difference, nothing missing on either side.
    #[must_use]
    pub fn agrees(&self) -> bool {
        self.differences.is_empty() && self.missing_theirs.is_empty() && self.missing_ours.is_empty()
    }

    /// Whether the total difference reaches the [clearing
    /// threshold](CLEARING_THRESHOLD_KWH): `|theirs − ours| ≥ 100 kWh` for this TR and
    /// measure. Below it, the process documents (a consultation draft) advise accepting
    /// the values rather than starting a clearing.
    #[doc(alias = "Clearinggrenze")]
    #[must_use]
    pub fn clearing_threshold_reached(&self) -> bool {
        self.total_difference_kwh.abs() >= CLEARING_THRESHOLD_KWH
    }
}

/// Compare a settlement with the other party's lost energy per quarter hour (BilAReM 6.4.3).
///
/// Both sides are rounded with [`round_kwh`](crate::round_kwh) first, so values that
/// differ only below 0.0005 kWh agree. Differences are signed `theirs − ours`.
///
/// ```
/// # use bilarem::settlement::{Plant, Row};
/// # use bilarem::{Direction, Measure, Method, settle, limit::Limit};
/// # use rust_decimal_macros::dec;
/// # let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T10:30+02:00".parse()?, Direction::Negative)?;
/// # let lim = Limit::ReferenceProfile { instructed_kw: dec!(300) };
/// # let rows = [
/// #     Row::new("2026-07-14T09:45+02:00".parse()?).actual(dec!(500)),
/// #     Row::new("2026-07-14T10:00+02:00".parse()?).limit(lim),
/// #     Row::new("2026-07-14T10:15+02:00".parse()?).limit(lim),
/// # ];
/// use bilarem::compare;
///
/// let ours = settle(&measure, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows)?;
/// let theirs = [("2026-07-14T10:00+02:00".parse()?, dec!(50)), ("2026-07-14T10:15+02:00".parse()?, dec!(51))];
/// let c = compare(&ours, &theirs)?;
/// assert!(!c.agrees());
/// assert_eq!(c.total_difference_kwh, dec!(1));
/// assert!(!c.clearing_threshold_reached()); // 1 kWh: not worth a clearing
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::DuplicateQuarterHour`] if they sent a quarter hour twice;
/// [`Error::Overflow`].
#[doc(alias = "Abgleich")]
pub fn compare(ours: &Settlement, theirs: &[(QuarterHour, Decimal)]) -> Result<Comparison> {
    let mut remaining: BTreeMap<QuarterHour, Decimal> = BTreeMap::new();
    for &(quarter, kwh) in theirs {
        if remaining.insert(quarter, num::round_kwh(kwh)).is_some() {
            return Err(Error::DuplicateQuarterHour { quarter });
        }
    }
    let theirs_total_kwh = num::sum(remaining.values().copied(), CH)?;
    let mut differences = Vec::new();
    let mut missing_theirs = Vec::new();
    for q in &ours.quarters {
        let ours_kwh = q.rounded_kwh();
        match remaining.remove(&q.quarter) {
            None => missing_theirs.push(q.quarter),
            Some(theirs_kwh) if theirs_kwh != ours_kwh => differences.push(Difference {
                quarter: q.quarter,
                ours_kwh,
                theirs_kwh,
                difference_kwh: num::sub(theirs_kwh, ours_kwh, CH)?,
                binding: q.result.binding(),
            }),
            Some(_) => {}
        }
    }
    Ok(Comparison {
        differences,
        missing_theirs,
        missing_ours: remaining.into_iter().collect(),
        ours_total_kwh: ours.total_kwh,
        theirs_total_kwh,
        total_difference_kwh: num::sub(theirs_total_kwh, ours.total_kwh, CH)?,
    })
}

fn signed(kwh: Decimal) -> String {
    let s = kwh3(kwh);
    if kwh.is_sign_negative() || kwh.is_zero() { s } else { format!("+{s}") }
}

impl fmt::Display for Comparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.agrees() {
            return write!(f, "Agreed: {} kWh on both sides", kwh3(self.ours_total_kwh));
        }
        write!(
            f,
            "Differ by {} kWh: theirs {} kWh, ours {} kWh",
            signed(self.total_difference_kwh),
            kwh3(self.theirs_total_kwh),
            kwh3(self.ours_total_kwh)
        )?;
        let verdict = if self.clearing_threshold_reached() {
            "reached: a counter-proposal is warranted"
        } else {
            "not reached: accept the values rather than start a clearing"
        };
        write!(
            f,
            "\nClearing threshold of {} kWh per TR and measure {verdict} (Rahmendokument 6.1.5, draft)",
            CLEARING_THRESHOLD_KWH
        )?;
        if !self.differences.is_empty() {
            write!(
                f,
                "\n\n{:<22}  {:>12}  {:>12}  {:>12}  Our binding",
                "Quarter hour", "Ours kWh", "Theirs kWh", "Δ kWh"
            )?;
            for d in &self.differences {
                write!(
                    f,
                    "\n{:<22}  {:>12}  {:>12}  {:>12}  {}",
                    d.quarter.to_string(),
                    kwh3(d.ours_kwh),
                    kwh3(d.theirs_kwh),
                    signed(d.difference_kwh),
                    d.binding
                )?;
            }
        }
        if !self.missing_theirs.is_empty() {
            f.write_str("\n\nMissing on their side:")?;
            for q in &self.missing_theirs {
                write!(f, "\n  {q}")?;
            }
        }
        if !self.missing_ours.is_empty() {
            f.write_str("\n\nMissing on our side:")?;
            for (q, kwh) in &self.missing_ours {
                write!(f, "\n  {q}  {} kWh", kwh3(*kwh))?;
            }
        }
        Ok(())
    }
}
