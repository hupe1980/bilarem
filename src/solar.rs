//! Solar: BilAReM 3.2.4.
//!
//! - [`exact`]: the exact and the simplified method (3.2.4.1, 3.2.4.2); they differ only
//!   in where the irradiance comes from (a sensor at the plant, or a provider's values
//!   converted to the module plane).
//! - [`flat_rate`] with [`plant_factor`]: the flat-rate method (3.2.4.3).
//! - [`comparison_day`]: the day that scales the irradiance.

use std::collections::BTreeMap;

use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::error::{Chapter, Error, Rejections, Result};
use crate::num;
use crate::result::{Binding, Clamp, QuarterResult, Term};
use crate::time::{Measure, QuarterHour, Restriction};
use crate::wind::{Side, bounds, month_of, sorted};

/// The comparison day's means: `P_VZ,ist` and `G_VZ`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Reference {
    /// `P_VZ,ist`: mean actual feed-in on the comparison day, kW.
    pub actual_kw: Decimal,
    /// `G_VZ`: mean irradiance on the comparison day, kW/m² (> 0).
    pub irradiance_kw_m2: Decimal,
}

impl From<&ComparisonDay> for Reference {
    fn from(d: &ComparisonDay) -> Self {
        Self { actual_kw: d.actual_kw, irradiance_kw_m2: d.irradiance_kw_m2 }
    }
}

/// Inputs of [`exact`] for one quarter hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ExactInputs {
    /// `G_i`: mean irradiance in the quarter hour, module plane, kW/m² (≥ 0).
    pub irradiance_kw_m2: Decimal,
    /// The comparison day's means.
    pub reference: Reference,
    /// `P_WR`: inverter power of the TR, kW (shared inverters split by installed
    /// capacity).
    pub inverter_kw: Decimal,
    /// `P_mbA,i`, `None` if there was none.
    pub market_kw: Option<Decimal>,
    /// `P_bean,i`, `None` if the TR was fully available.
    pub available_kw: Option<Decimal>,
    /// `P_lim,i`.
    pub limit_kw: Decimal,
    /// Rated power of the TR, the plausibility cap (≥ 0).
    pub rated_kw: Decimal,
}

/// Lost energy of a solar TR in one quarter hour, exact or simplified method
/// (BilAReM 3.2.4.1, 3.2.4.2).
///
/// **Formula**: `W_A,i = max{0; (min(P_VZ,ist ÷ G_VZ × G_i; P_WR; P_mbA,i; P_bean,i) −
/// P_lim,i) × ¼ h}`, the first term capped at the rated power and computed as
/// `P_VZ,ist × G_i ÷ G_VZ` (multiply first).
///
/// ```
/// use bilarem::solar;
/// use rust_decimal_macros::dec;
///
/// let r = solar::exact(&solar::ExactInputs {
///     irradiance_kw_m2: dec!(0.6),
///     reference: solar::Reference { actual_kw: dec!(800), irradiance_kw_m2: dec!(0.4) },
///     inverter_kw: dec!(1500),
///     market_kw: None,
///     available_kw: None,
///     limit_kw: dec!(200),
///     rated_kw: dec!(1400),
/// })?;
/// assert_eq!(r.kwh(), dec!(250)); // min(1 200, 1 500) − 200, × ¼ h
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Negative`]; [`Error::DivisionByZero`] for `G_VZ ≤ 0`; [`Error::Overflow`]
/// (e.g. a comparison irradiance of 1e-28 kW/m²).
#[doc(alias = "Spitzabrechnung")]
#[doc(alias = "vereinfachte Spitzabrechnung")]
pub fn exact(inputs: &ExactInputs) -> Result<QuarterResult> {
    let ch = Chapter::SOLAR_EXACT;
    let g = num::non_negative(inputs.irradiance_kw_m2, "irradiance_kw_m2")?;
    let rated = num::non_negative(inputs.rated_kw, "rated_kw")?;
    let actual = num::non_negative(inputs.reference.actual_kw, "reference actual_kw")?;
    let scaled = num::div(num::mul(actual, g, ch)?, inputs.reference.irradiance_kw_m2, "G_VZ", ch)?;
    let first = if scaled > rated {
        Term::new(Binding::RatedCap, rated)
    } else {
        Term::new(Binding::CorrectedTheoretical, scaled)
    };
    let terms = bounds(
        first,
        [Some(Term::new(Binding::Inverter, inputs.inverter_kw))],
        inputs.market_kw,
        inputs.available_kw,
    );
    QuarterResult::from_terms(terms, inputs.limit_kw, Clamp::AtLeastZero, ch)
}

/// Inputs of [`flat_rate`] for one quarter hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FlatRateInputs {
    /// The quarter hour (the plant factor depends on it).
    pub quarter: QuarterHour,
    /// `P_inst`: sum of the modules' rated power, kW (≥ 0).
    pub installed_kw: Decimal,
    /// `P_WR`: inverter power, kW.
    pub inverter_kw: Decimal,
    /// `P_mbA,i`, `None` if there was none.
    pub market_kw: Option<Decimal>,
    /// `P_bean,i`, `None` if the TR was fully available.
    pub available_kw: Option<Decimal>,
    /// `P_lim,i`.
    pub limit_kw: Decimal,
}

/// Lost energy of a solar TR in one quarter hour, flat-rate method (BilAReM 3.2.4.3).
///
/// **Formula**: `W_A,i = max{0; [min(AF × P_inst; P_WR; P_mbA,i; P_bean,i) − P_lim,i] ×
/// ¼ h}` with `AF` from [`plant_factor`]. (BilAReM 3.2.1 refers to this rule as "Kapitel
/// 3.2.3.3"; it is 3.2.4.3.)
///
/// # Errors
///
/// [`Error::Negative`] for a negative installed capacity; [`Error::Overflow`].
#[doc(alias = "Pauschal-Abrechnung")]
pub fn flat_rate(inputs: &FlatRateInputs) -> Result<QuarterResult> {
    let ch = Chapter::SOLAR_FLAT_RATE;
    let installed = num::non_negative(inputs.installed_kw, "installed_kw")?;
    let theoretical = num::mul(plant_factor(inputs.quarter), installed, ch)?;
    let terms = bounds(
        Term::new(Binding::PlantFactor, theoretical),
        [Some(Term::new(Binding::Inverter, inputs.inverter_kw))],
        inputs.market_kw,
        inputs.available_kw,
    );
    QuarterResult::from_terms(terms, inputs.limit_kw, Clamp::AtLeastZero, ch)
}

/// The plant factor `AF` of a quarter hour (BilAReM 3.2.4.3).
///
/// The table's clock is **UTC+1 all year**: summer (01.03.–31.10.) 06:00–09:00 0.2456,
/// 09:00–15:00 0.6189, 15:00–19:00 0.2456, else 0; winter (01.11.–28./29.02.)
/// 09:00–10:00 0.2796, 10:00–14:00 0.5030, 14:00–16:45 0.2796, else 0. The season is read
/// on the same clock; it differs from the Berlin date only between 00:00 and 01:00, where
/// the factor is 0 in both seasons.
///
/// ```
/// use bilarem::{QuarterHour, solar::plant_factor};
/// use rust_decimal_macros::dec;
///
/// // 12:00 Berlin summer time is 11:00 UTC+1.
/// let q: QuarterHour = "2026-07-14T12:00+02:00".parse()?;
/// assert_eq!(plant_factor(q), dec!(0.6189));
/// # Ok::<(), bilarem::Error>(())
/// ```
#[doc(alias = "Anlagenfaktor")]
#[doc(alias = "AF")]
#[must_use]
pub fn plant_factor(quarter: QuarterHour) -> Decimal {
    let t = quarter.utc_plus_one();
    let hm = (t.hour(), t.minute());
    let af = |ten_thousandths: i64| Decimal::new(ten_thousandths, 4);
    if (3..=10).contains(&t.month()) {
        match hm {
            (6..=8, _) => af(2456),
            (9..=14, _) => af(6189),
            (15..=18, _) => af(2456),
            _ => Decimal::ZERO,
        }
    } else {
        match hm {
            (9, _) => af(2796),
            (10..=13, _) => af(5030),
            (14 | 15, _) | (16, 0..=44) => af(2796),
            _ => Decimal::ZERO,
        }
    }
}

/// One quarter hour of the TR's own series, offered to [`comparison_day`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Candidate {
    /// The quarter hour; each at most once.
    pub quarter: QuarterHour,
    /// `P_ist`: measured mean, kW.
    pub actual_kw: Decimal,
    /// Mean irradiance, kW/m².
    pub irradiance_kw_m2: Decimal,
    /// Unavailability or market adjustment in the quarter hour, `None` if neither.
    pub restriction: Option<Restriction>,
}

/// The day BilAReM 3.2.4.1 admits, and its means.
#[doc(alias = "Vergleichstag")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ComparisonDay {
    /// The Berlin calendar day.
    pub date: Date,
    /// Which side of the measure.
    pub side: Side,
    /// The quarter hours the means use.
    pub quarters: Vec<QuarterHour>,
    /// `P_VZ,ist`: mean feed-in over those quarter hours, kW.
    pub actual_kw: Decimal,
    /// `G_VZ`: mean irradiance over the same, kW/m².
    pub irradiance_kw_m2: Decimal,
}

/// Select the comparison day for solar (BilAReM 3.2.4.1).
///
/// **Rule**: the last day before or the first day after the measure on which no measure
/// against the SR took place; at equal distance the day before; never a day of the
/// following month. Only quarter hours with **at least 10 %** of the rated power and
/// without unavailability or market adjustment count for the means; a day qualifies only
/// if a quarter hour reached **more than 10 %** ("zurückzugehen bis zu dem letzten Tag, an
/// dem eine Viertelstunde mit mehr als 10 % Einspeisung stattgefunden hat").
///
/// **Reading**: the previous month is allowed (as for the wind window); days are Berlin
/// days; the step-back rule is applied forward on the side after the measure as well.
/// `measure_days` lists the other days with a measure against the SR; the measure's own
/// days are excluded without being listed.
///
/// # Errors
///
/// [`Error::NoComparisonDay`] with the rejection counts (the text names no substitute);
/// [`Error::DuplicateQuarterHour`]; [`Error::Negative`]; [`Error::Overflow`].
#[doc(alias = "Vergleichstag")]
pub fn comparison_day(
    candidates: &[Candidate],
    measure: &Measure,
    measure_days: &[Date],
    rated_kw: Decimal,
) -> Result<ComparisonDay> {
    let ch = Chapter::SOLAR_EXACT;
    let threshold = num::mul(num::non_negative(rated_kw, "rated_kw")?, num::TEN_PERCENT, ch)?;
    let first_day = measure.start().berlin_date();
    let last_day = measure.last_quarter_hour().berlin_date();
    let month = month_of(measure.start());

    let mut rejections = Rejections::default();
    let mut days: BTreeMap<Date, Vec<Candidate>> = BTreeMap::new();
    for c in sorted(candidates, |c| c.quarter)? {
        rejections.considered = rejections.considered.saturating_add(1);
        let day = c.quarter.berlin_date();
        if (first_day <= day && day <= last_day) || measure_days.contains(&day) {
            rejections.in_measure = rejections.in_measure.saturating_add(1);
        } else if month_of(c.quarter) > month {
            rejections.following_month = rejections.following_month.saturating_add(1);
        } else if c.restriction.is_some() {
            rejections.restricted = rejections.restricted.saturating_add(1);
        } else if c.actual_kw < threshold {
            rejections.below_threshold = rejections.below_threshold.saturating_add(1);
        } else {
            days.entry(day).or_default().push(c);
        }
    }
    let qualifies = |quarters: &Vec<Candidate>| quarters.iter().any(|c| c.actual_kw > threshold);
    let before = days.range(..first_day).rev().find(|(_, q)| qualifies(q));
    let after = days.range(last_day..).find(|(d, q)| **d > last_day && qualifies(q));
    let gap = |a: Date, b: Date| a.until(b).map(|s| s.get_days()).unwrap_or(i32::MAX);
    let (date, quarters, side) = match (before, after) {
        (Some((db, qb)), Some((da, qa))) => {
            if gap(last_day, *da) < gap(*db, first_day) {
                (*da, qa, Side::After)
            } else {
                (*db, qb, Side::Before)
            }
        }
        (Some((d, q)), None) => (*d, q, Side::Before),
        (None, Some((d, q))) => (*d, q, Side::After),
        (None, None) => return Err(Error::NoComparisonDay { measure_start: measure.start(), rejections }),
    };
    Ok(ComparisonDay {
        date,
        side,
        quarters: quarters.iter().map(|c| c.quarter).collect(),
        actual_kw: num::mean(quarters.iter().map(|c| c.actual_kw), ch)?,
        irradiance_kw_m2: num::mean(quarters.iter().map(|c| c.irradiance_kw_m2), ch)?,
    })
}
