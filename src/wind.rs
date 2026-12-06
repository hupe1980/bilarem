//! Wind: BilAReM 3.2.2 (onshore) and 3.2.3 (offshore).
//!
//! - [`exact`]: the exact and the simplified method (3.2.2.1, 3.2.2.2) and, with a
//!   Wind-Bin factor, the Wind-Bin method (3.2.3.2). The methods differ only in where the
//!   wind speed comes from, so one function serves all three.
//! - [`flat_rate`]: the flat-rate method (3.2.2.3).
//! - [`comparison_window`]: the four quarter hours that set the correction factor `KF`.
//! - [`last_unrestricted`]: `P_0` for the flat-rate method.
//! - [`CertifiedCurve`]: the certified power-curve lookup (3.2.2.1).
//! - [`bin`]: the Wind-Bin factors (3.2.3.2).

pub mod bin;
mod curve;

use core::fmt;

use rust_decimal::Decimal;

pub use curve::{Averaging, CertifiedCurve};

use crate::error::{Chapter, Error, Rejections, Result};
use crate::num;
use crate::result::{Binding, Clamp, QuarterResult, Term};
use crate::time::{Measure, QuarterHour, Restriction};

/// How the theoretical output is corrected: the comparison window's ratio (3.2.2.1) or a
/// Wind-Bin factor (3.2.3.2).
#[doc(alias = "Korrekturfaktor")]
#[doc(alias = "KF")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case"))]
pub enum Correction {
    /// `KF = P_VZ,ist ÷ P_VZ,theo`, applied as one quotient
    /// `P_VZ,ist × P_theo,i ÷ P_VZ,theo` (multiply first; the Gründe make `KF` a symbol
    /// only "der Übersichtlichkeit", S. 52 f.).
    Ratio {
        /// `P_VZ,ist`: measured mean over the comparison window, kW.
        actual_kw: Decimal,
        /// `P_VZ,theo`: theoretical mean over the same quarter hours, kW.
        theoretical_kw: Decimal,
    },
    /// `KF_Bin = KF_LBin × KF_V` ([`bin::correction`]).
    #[doc(alias = "KF_Bin")]
    Bin {
        /// `KF_Bin` (≥ 0).
        factor: Decimal,
    },
}

impl From<&ComparisonWindow> for Correction {
    fn from(w: &ComparisonWindow) -> Self {
        Self::Ratio { actual_kw: w.actual_kw, theoretical_kw: w.theoretical_kw }
    }
}

/// Inputs of [`exact`] for one quarter hour; powers are quarter-hour means in kW.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ExactInputs {
    /// `P_theo,i`: theoretical output from the certified curve, kW (≥ 0).
    pub theoretical_kw: Decimal,
    /// The correction factor's source.
    pub correction: Correction,
    /// `P_mbA,i`: power set by a market-driven adjustment, `None` if there was none.
    pub market_kw: Option<Decimal>,
    /// `P_bean,i`: available power (installed minus unavailability), `None` if the TR was
    /// fully available.
    pub available_kw: Option<Decimal>,
    /// `P_lim,i`: the limit ([`Limit::value_kw`](crate::limit::Limit::value_kw)).
    pub limit_kw: Decimal,
    /// Rated power of the TR, the plausibility cap of the corrected output (≥ 0).
    pub rated_kw: Decimal,
}

/// Lost energy of a wind TR in one quarter hour, exact, simplified or Wind-Bin method
/// (BilAReM 3.2.2.1, 3.2.2.2, 3.2.3.2).
///
/// **Formula**: `W_A,i = max{0; (min(KF·P_theo,i; P_mbA,i; P_bean,i) − P_lim,i) × ¼ h}`,
/// `KF·P_theo,i` capped at the rated power. With [`Correction::Ratio`] the product is
/// computed as `P_VZ,ist × P_theo,i ÷ P_VZ,theo`.
///
/// ```
/// use bilarem::{Binding, wind};
/// use rust_decimal_macros::dec;
///
/// // KF 0.9 would give 3 150 kW from 3 500 kW: above the 3 000 kW rating, so capped.
/// let r = wind::exact(&wind::ExactInputs {
///     theoretical_kw: dec!(3500),
///     correction: wind::Correction::Ratio { actual_kw: dec!(1800), theoretical_kw: dec!(2000) },
///     market_kw: None,
///     available_kw: None,
///     limit_kw: dec!(600),
///     rated_kw: dec!(3000),
/// })?;
/// assert_eq!((r.kwh(), r.binding()), (dec!(600), Binding::RatedCap));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Negative`] for a negative theoretical output, rating, mean or factor;
/// [`Error::DivisionByZero`] for `P_VZ,theo ≤ 0`; [`Error::Overflow`].
#[doc(alias = "Spitzabrechnung")]
#[doc(alias = "vereinfachte Spitzabrechnung")]
#[doc(alias = "Wind-Bin-Verfahren")]
pub fn exact(inputs: &ExactInputs) -> Result<QuarterResult> {
    let theoretical = num::non_negative(inputs.theoretical_kw, "theoretical_kw")?;
    let rated = num::non_negative(inputs.rated_kw, "rated_kw")?;
    let (corrected, chapter) = match inputs.correction {
        Correction::Ratio { actual_kw, theoretical_kw } => {
            let actual = num::non_negative(actual_kw, "comparison actual_kw")?;
            let ch = Chapter::WIND_EXACT;
            (num::div(num::mul(actual, theoretical, ch)?, theoretical_kw, "P_VZ,theo", ch)?, ch)
        }
        Correction::Bin { factor } => {
            let ch = Chapter::WIND_BIN;
            (num::mul(num::non_negative(factor, "KF_Bin")?, theoretical, ch)?, ch)
        }
    };
    let first = if corrected > rated {
        Term::new(Binding::RatedCap, rated)
    } else {
        Term::new(Binding::CorrectedTheoretical, corrected)
    };
    let terms = bounds(first, [None], inputs.market_kw, inputs.available_kw);
    QuarterResult::from_terms(terms, inputs.limit_kw, Clamp::AtLeastZero, chapter)
}

/// Inputs of [`flat_rate`] for one quarter hour, kW.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FlatRateInputs {
    /// `P_0`: the last fully measured, unrestricted quarter hour before the measure
    /// ([`last_unrestricted`]). The text writes "in kWh"; it is a power, kW (as in 3.3.2).
    pub last_unrestricted_kw: Decimal,
    /// `P_inst`: installed capacity of the TR (≥ 0).
    pub installed_kw: Decimal,
    /// `P_mbA,i`, `None` if there was none.
    pub market_kw: Option<Decimal>,
    /// `P_bean,i`, `None` if the TR was fully available.
    pub available_kw: Option<Decimal>,
    /// `P_lim,i`.
    pub limit_kw: Decimal,
}

/// Lost energy of a wind TR in one quarter hour, flat-rate method (BilAReM 3.2.2.3).
///
/// **Formula**: `W_A,i = max{0; [min(P_0; P_inst; P_mbA,i; P_bean,i) − P_lim,i] × ¼ h}`.
///
/// ```
/// use bilarem::wind;
/// use rust_decimal_macros::dec;
///
/// let r = wind::flat_rate(&wind::FlatRateInputs {
///     last_unrestricted_kw: dec!(1200),
///     installed_kw: dec!(2000),
///     market_kw: None,
///     available_kw: None,
///     limit_kw: dec!(200),
/// })?;
/// assert_eq!(r.kwh(), dec!(250));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Negative`] for a negative installed capacity; [`Error::Overflow`].
#[doc(alias = "Pauschal-Abrechnung")]
pub fn flat_rate(inputs: &FlatRateInputs) -> Result<QuarterResult> {
    let installed = num::non_negative(inputs.installed_kw, "installed_kw")?;
    let terms = bounds(
        Term::new(Binding::LastUnrestricted, inputs.last_unrestricted_kw),
        [Some(Term::new(Binding::Installed, installed))],
        inputs.market_kw,
        inputs.available_kw,
    );
    QuarterResult::from_terms(terms, inputs.limit_kw, Clamp::AtLeastZero, Chapter::WIND_FLAT_RATE)
}

/// The terms of a minimum in the text's order: the theoretical term, fixed bounds, then
/// `P_mbA` and `P_bean` where present.
pub(crate) fn bounds<const N: usize>(
    first: Term,
    fixed: [Option<Term>; N],
    market_kw: Option<Decimal>,
    available_kw: Option<Decimal>,
) -> Vec<Term> {
    let mut terms = Vec::with_capacity(N.saturating_add(3));
    terms.push(first);
    terms.extend(fixed.into_iter().flatten());
    terms.extend(market_kw.map(|kw| Term::new(Binding::Market, kw)));
    terms.extend(available_kw.map(|kw| Term::new(Binding::Available, kw)));
    terms
}

/// One quarter hour of the TR's own series, offered to [`comparison_window`] and
/// [`last_unrestricted`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Candidate {
    /// The quarter hour; each at most once.
    pub quarter: QuarterHour,
    /// `P_ist`: measured mean, kW.
    pub actual_kw: Decimal,
    /// `P_theo`: theoretical mean from the certified curve, kW.
    pub theoretical_kw: Decimal,
    /// `false` for a substitute value, a partial interval or a fault.
    pub fully_measured: bool,
    /// What restricted the feed-in, `None` if nothing did ("uneingeschränkt",
    /// BilAReM 1).
    pub restriction: Option<Restriction>,
}

/// The side of the measure a comparison window or day was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum Side {
    /// Before the measure; wins at equal distance.
    #[doc(alias = "davor")]
    Before,
    /// After the measure, within the measure's month.
    #[doc(alias = "danach")]
    After,
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Before => "before",
            Self::After => "after",
        })
    }
}

/// The four quarter hours BilAReM 3.2.2.1 admits, and the means they give.
#[doc(alias = "Vergleichszeitraum")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ComparisonWindow {
    /// The quarter hours, ascending.
    pub quarters: [QuarterHour; 4],
    /// `P_VZ,ist`: mean measured output, kW.
    pub actual_kw: Decimal,
    /// `P_VZ,theo`: mean theoretical output, kW.
    pub theoretical_kw: Decimal,
    /// Which side of the measure.
    pub side: Side,
}

impl ComparisonWindow {
    /// `KF = P_VZ,ist ÷ P_VZ,theo`, for the trace; [`exact`] multiplies first instead.
    ///
    /// # Errors
    ///
    /// [`Error::DivisionByZero`] for `P_VZ,theo ≤ 0`.
    pub fn correction_factor(&self) -> Result<Decimal> {
        num::div(self.actual_kw, self.theoretical_kw, "P_VZ,theo", Chapter::WIND_EXACT)
    }
}

impl fmt::Display for ComparisonWindow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [first, .., last] = self.quarters;
        write!(
            f,
            "comparison window {} the measure, {} to {}: P_VZ,ist {} kW / P_VZ,theo {} kW",
            self.side,
            first,
            last.next().unwrap_or(last),
            self.actual_kw.normalize(),
            self.theoretical_kw.normalize()
        )
    }
}

/// Sorts candidates by quarter hour; a quarter hour given twice is an error.
pub(crate) fn sorted<T: Copy>(items: &[T], quarter: impl Fn(&T) -> QuarterHour) -> Result<Vec<T>> {
    let mut v = items.to_vec();
    v.sort_by_key(|c| quarter(c));
    for pair in v.windows(2) {
        if let [a, b] = pair {
            if quarter(a) == quarter(b) {
                return Err(Error::DuplicateQuarterHour { quarter: quarter(a) });
            }
        }
    }
    Ok(v)
}

/// The Berlin (year, month) of a quarter hour.
pub(crate) fn month_of(q: QuarterHour) -> (i16, i8) {
    let d = q.berlin_date();
    (d.year(), d.month())
}

/// Select the comparison window for the wind correction factor (BilAReM 3.2.2.1).
///
/// **Rule**: the nearest four contiguous quarter hours before the quarter hour in which
/// the measure begins, or after the one in which it ends, in which the TR was fully
/// measured, fed in without restriction and reached **at least 10 %** of its rated power;
/// at equal distance the four before; never from the following month ("Viertelstunden aus
/// dem Folgemonat werden nicht verwendet").
///
/// **Reading**:
/// - The **previous** month is allowed: the text excludes only the following one, and the
///   Gründe's reason (actual values correctable until the 4th working day of the following
///   month, Beschluss S. 53) does not reach back.
/// - "Folgemonat" is any Berlin month after the month in which the measure **starts**;
///   the other reading (after the month in which it ends) differs only for measures
///   across a month end.
/// - Months are Berlin months whatever offset the instants were written with.
///
/// Candidates may come in any order; the selection is one pass after a sort.
///
/// ```
/// use bilarem::{Direction, Measure, QuarterHour, wind};
/// use rust_decimal_macros::dec;
///
/// // A measure from 00:15 on 1 October (Berlin): the window lies on 30 September.
/// let measure = Measure::new("2026-10-01T00:15+02:00".parse()?, "2026-10-01T02:00+02:00".parse()?, Direction::Negative)?;
/// let start: QuarterHour = "2026-09-30T23:00+02:00".parse()?;
/// let candidates: Vec<wind::Candidate> = std::iter::successors(Some(start), |q| q.next())
///     .take(4)
///     .map(|quarter| wind::Candidate {
///         quarter,
///         actual_kw: dec!(900),
///         theoretical_kw: dec!(1000),
///         fully_measured: true,
///         restriction: None,
///     })
///     .collect();
/// let w = wind::comparison_window(&candidates, &measure, dec!(2000))?;
/// assert_eq!(w.side, wind::Side::Before);
/// assert_eq!(w.correction_factor()?, dec!(0.9));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::NoComparisonWindow`] with the rejection counts and the text's remedy (a
/// neighbouring TR's theoretical values); [`Error::DuplicateQuarterHour`];
/// [`Error::Negative`] for a negative rating; [`Error::Overflow`].
#[doc(alias = "Vergleichszeitraum")]
pub fn comparison_window(
    candidates: &[Candidate],
    measure: &Measure,
    rated_kw: Decimal,
) -> Result<ComparisonWindow> {
    let ch = Chapter::WIND_EXACT;
    let threshold = num::mul(num::non_negative(rated_kw, "rated_kw")?, num::TEN_PERCENT, ch)?;
    let all = sorted(candidates, |c| c.quarter)?;
    let month = month_of(measure.start());
    let mut rejections = Rejections { considered: all.len(), ..Rejections::default() };

    let mut run: Vec<Candidate> = Vec::with_capacity(4);
    let mut before: Option<[Candidate; 4]> = None;
    let mut after: Option<[Candidate; 4]> = None;
    for c in all {
        let admissible = if measure.contains(c.quarter) {
            rejections.in_measure = rejections.in_measure.saturating_add(1);
            false
        } else if month_of(c.quarter) > month {
            rejections.following_month = rejections.following_month.saturating_add(1);
            false
        } else if !c.fully_measured {
            rejections.not_fully_measured = rejections.not_fully_measured.saturating_add(1);
            false
        } else if c.restriction.is_some() {
            rejections.restricted = rejections.restricted.saturating_add(1);
            false
        } else if c.actual_kw < threshold {
            rejections.below_threshold = rejections.below_threshold.saturating_add(1);
            false
        } else {
            true
        };
        if !admissible {
            run.clear();
            continue;
        }
        if run.last().is_some_and(|p| p.quarter.next() != Some(c.quarter)) {
            run.clear();
        }
        if run.len() == 4 {
            run.remove(0);
        }
        run.push(c);
        if let Ok(window) = <[Candidate; 4]>::try_from(run.as_slice()) {
            let [first, .., last] = window;
            if last.quarter < measure.start() {
                before = Some(window);
            } else if first.quarter > measure.last_quarter_hour() && after.is_none() {
                after = Some(window);
            }
        }
    }

    let distance_before = before.map(|[.., last]| last.quarter.quarters_until(measure.start()));
    let distance_after = after.map(|[first, ..]| measure.last_quarter_hour().quarters_until(first.quarter));
    let (window, side) = match (before, after, distance_before, distance_after) {
        (Some(b), Some(a), Some(db), Some(da)) => {
            if da < db {
                (a, Side::After)
            } else {
                (b, Side::Before)
            }
        }
        (Some(b), _, _, _) => (b, Side::Before),
        (None, Some(a), _, _) => (a, Side::After),
        (None, None, _, _) => {
            return Err(Error::NoComparisonWindow { measure_start: measure.start(), rejections });
        }
    };
    Ok(ComparisonWindow {
        quarters: window.map(|c| c.quarter),
        actual_kw: num::mean(window.iter().map(|c| c.actual_kw), ch)?,
        theoretical_kw: num::mean(window.iter().map(|c| c.theoretical_kw), ch)?,
        side,
    })
}

/// `P_0`: the last fully measured quarter hour before the measure in which the TR fed in
/// without restriction (BilAReM 3.2.2.3, 3.3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct LastUnrestricted {
    /// The quarter hour.
    pub quarter: QuarterHour,
    /// `P_0`: its measured mean, kW.
    pub actual_kw: Decimal,
}

/// Find `P_0` (BilAReM 3.2.2.3; the same definition in 3.3.2).
///
/// No 10 % threshold and no month bound apply: the text asks only for the last fully
/// measured, unrestricted quarter hour before the measure.
///
/// # Errors
///
/// [`Error::NoLastUnrestricted`], whose remedy is the reference-profile value the text
/// prescribes without quarter-hour metering; [`Error::DuplicateQuarterHour`].
#[doc(alias = "P_0")]
#[doc(alias = "letzte vollständig gemessene Viertelstunde")]
pub fn last_unrestricted(candidates: &[Candidate], measure: &Measure) -> Result<LastUnrestricted> {
    let all = sorted(candidates, |c| c.quarter)?;
    all.iter()
        .rev()
        .find(|c| c.quarter < measure.start() && c.fully_measured && c.restriction.is_none())
        .map(|c| LastUnrestricted { quarter: c.quarter, actual_kw: c.actual_kw })
        .ok_or(Error::NoLastUnrestricted { measure_start: measure.start() })
}
