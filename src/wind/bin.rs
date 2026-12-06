//! The Wind-Bin method of BilAReM 3.2.3.2: correction factors per wind-speed bin.
//!
//! `KF_Bin = KF_LBin × KF_V`, applied as [`Correction::Bin`](super::Correction::Bin) in
//! [`exact`](super::exact). Offshore operators elect it by 30.11. of the year before
//! ([`Method::WindBin`](crate::method::Method::WindBin)).

use std::collections::BTreeMap;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

use super::CertifiedCurve;
use crate::error::{Chapter, Error, Result};
use crate::num;

const CH: Chapter = Chapter::WIND_BIN;
const MIN_PAIRS: usize = 3;
const MIN_MINUTES: u32 = 30;
const HALF: Decimal = Decimal::from_parts(5, 0, 0, false, 1);

/// A wind-speed bin of 0.5 m/s centred on a multiple of 0.5 m/s (DIN EN 61400-12-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Bin(i64);

impl Bin {
    /// The bin of a wind speed: `round(2 v)`, half away from zero (7.74 m/s → 7.5 m/s,
    /// 7.75 m/s → 8.0 m/s).
    ///
    /// # Errors
    ///
    /// [`Error::Negative`] for a negative speed; [`Error::Overflow`].
    pub fn of(speed_ms: Decimal) -> Result<Self> {
        let doubled = num::mul(num::non_negative(speed_ms, "speed_ms")?, Decimal::TWO, CH)?;
        doubled
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
            .map(Self)
            .ok_or(Error::Overflow { chapter: CH })
    }

    /// The bin's index: its centre in half metres per second.
    #[must_use]
    pub const fn index(self) -> i64 {
        self.0
    }

    /// The bin's centre, m/s.
    #[must_use]
    pub fn centre_ms(self) -> Decimal {
        Decimal::from(self.0).checked_mul(HALF).unwrap_or(Decimal::MAX)
    }
}

/// `KF_LBin = P̄_Bin ÷ P_zertLK ≥ 0` for one bin from its measured powers (3.2.3.2).
///
/// **Rule**: valid with at least 3 pairs (`m ≥ 3`) **and** at least 30 minutes of valid
/// data ("hinreichend befüllt"); a negative mean is clamped to 0. `certified_kw` is the
/// certified curve's power at the bin; [`stats`] evaluates it at the bin's mean speed.
///
/// ```
/// use bilarem::wind::bin;
/// use rust_decimal_macros::dec;
///
/// assert_eq!(bin::power_factor(&[dec!(900), dec!(950), dec!(1000)], 10, dec!(1000))?, dec!(0.95));
/// // Three one-minute samples are only 3 minutes of data.
/// assert!(bin::power_factor(&[dec!(900), dec!(950), dec!(1000)], 1, dec!(1000)).is_err());
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::BinUnderfilled`]; [`Error::DivisionByZero`] for `P_zertLK ≤ 0`.
#[doc(alias = "Leistungsfaktor")]
#[doc(alias = "KF_LBin")]
pub fn power_factor(
    powers_kw: &[Decimal],
    minutes_per_sample: u32,
    certified_kw: Decimal,
) -> Result<Decimal> {
    let samples = powers_kw.len();
    let minutes = u32::try_from(samples).unwrap_or(u32::MAX).saturating_mul(minutes_per_sample);
    if samples < MIN_PAIRS || minutes < MIN_MINUTES {
        return Err(Error::BinUnderfilled { samples, minutes });
    }
    let mean = num::mean(powers_kw.iter().copied(), CH)?;
    Ok(num::div(mean, certified_kw, "P_zertLK", CH)?.max(Decimal::ZERO))
}

/// One SCADA pair (wind speed, power) of a TR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Sample {
    /// Wind speed, m/s (≥ 0).
    pub speed_ms: Decimal,
    /// Power, kW.
    pub kw: Decimal,
    /// `false` outside fault-free operation (DIN EN 61400-12-1) or while the TR could not
    /// feed in without restriction.
    pub valid: bool,
}

/// What one bin holds in one month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct BinStats {
    /// The bin.
    pub bin: Bin,
    /// Pairs `m`.
    pub samples: usize,
    /// Minutes of valid data.
    pub minutes: u32,
    /// Mean wind speed, m/s.
    pub mean_speed_ms: Decimal,
    /// `P̄_Bin`: mean power, kW.
    pub mean_kw: Decimal,
    /// `KF_LBin`, `None` if the bin is not valid this month.
    pub factor: Option<Decimal>,
}

/// Group a month's SCADA pairs into bins and compute each `KF_LBin` (3.2.3.2).
///
/// Pairs that are not valid, or below 10 % of the rated power, are left out. Each bin's
/// mean speed and mean power form its "Durchschnittswertepaar"; `P_zertLK` is the
/// certified curve at the bin's **mean speed**. Other reading: the curve at the bin
/// centre (differs by the curve's slope over at most 0.25 m/s).
///
/// # Errors
///
/// [`Error::Negative`] for a negative speed or rating; [`Error::Overflow`].
pub fn stats(
    samples: &[Sample],
    minutes_per_sample: u32,
    curve: &CertifiedCurve,
    rated_kw: Decimal,
) -> Result<Vec<BinStats>> {
    let threshold = num::mul(num::non_negative(rated_kw, "rated_kw")?, num::TEN_PERCENT, CH)?;
    let mut groups: BTreeMap<Bin, (Vec<Decimal>, Vec<Decimal>)> = BTreeMap::new();
    for s in samples.iter().filter(|s| s.valid && s.kw >= threshold) {
        let entry = groups.entry(Bin::of(s.speed_ms)?).or_default();
        entry.0.push(s.speed_ms);
        entry.1.push(s.kw);
    }
    groups
        .into_iter()
        .map(|(bin, (speeds, powers))| {
            let mean_speed_ms = num::mean(speeds, CH)?;
            let mean_kw = num::mean(powers.iter().copied(), CH)?;
            let certified = curve.theoretical_kw(mean_speed_ms)?;
            let factor = match power_factor(&powers, minutes_per_sample, certified) {
                Ok(f) => Some(f),
                Err(Error::BinUnderfilled { .. } | Error::DivisionByZero { .. }) => None,
                Err(e) => return Err(e),
            };
            Ok(BinStats {
                bin,
                samples: powers.len(),
                minutes: u32::try_from(powers.len()).unwrap_or(u32::MAX).saturating_mul(minutes_per_sample),
                mean_speed_ms,
                mean_kw,
                factor,
            })
        })
        .collect()
}

/// Where a bin's factor came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum BinSource {
    /// The month's own valid bin.
    Month,
    /// Substitute 1: the previous month ("Vormonat").
    #[doc(alias = "Vormonat")]
    PreviousMonth,
    /// Substitute 2: the following month ("Folgemonat").
    #[doc(alias = "Folgemonat")]
    FollowingMonth,
    /// Substitute 3: the mean of the twelve months before.
    TwelveMonthMean,
    /// No substitute: `KF_LBin = 1`.
    Default,
    /// Below cut-in or above cut-out: `KF_LBin = 1`.
    OutsideCurve,
}

/// A resolved `KF_LBin` with its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct BinFactor {
    /// The bin of the quarter hour's wind speed.
    pub bin: Bin,
    /// `KF_LBin`.
    pub factor: Decimal,
    /// Where it came from.
    pub source: BinSource,
}

/// `KF_LBin` for a quarter hour's wind speed, with the substitute chain (3.2.3.2).
///
/// **Rule**: 1 outside cut-in/cut-out; else the month's valid factor; else, in this order,
/// the previous month, the following month, the twelve-month mean ("Reihenfolge
/// einhalten"); else 1. The twelve-month mean is the caller's, per bin, because the text
/// does not say whether factors or pairs are pooled.
///
/// # Errors
///
/// [`Error::Negative`] for a negative speed; [`Error::Overflow`].
pub fn resolve(
    speed_ms: Decimal,
    curve: &CertifiedCurve,
    month: &[BinStats],
    previous: &[BinStats],
    following: &[BinStats],
    twelve_month_mean: &[(Bin, Decimal)],
) -> Result<BinFactor> {
    let bin = Bin::of(speed_ms)?;
    if !curve.covers(speed_ms) {
        return Ok(BinFactor { bin, factor: Decimal::ONE, source: BinSource::OutsideCurve });
    }
    let find = |stats: &[BinStats]| stats.iter().find(|s| s.bin == bin).and_then(|s| s.factor);
    let (factor, source) = find(month)
        .map(|f| (f, BinSource::Month))
        .or_else(|| find(previous).map(|f| (f, BinSource::PreviousMonth)))
        .or_else(|| find(following).map(|f| (f, BinSource::FollowingMonth)))
        .or_else(|| {
            twelve_month_mean.iter().find(|(b, _)| *b == bin).map(|&(_, f)| (f, BinSource::TwelveMonthMean))
        })
        .unwrap_or((Decimal::ONE, BinSource::Default));
    Ok(BinFactor { bin, factor, source })
}

/// `KF_V = E_Einsp ÷ ΣE_WEA ∈ ]0;1[`: in-park losses over twelve months (3.2.3.2).
///
/// ```
/// use bilarem::wind::bin;
/// use rust_decimal_macros::dec;
///
/// assert_eq!(bin::loss_factor(dec!(970), dec!(1000))?, dec!(0.97));
/// assert!(bin::loss_factor(dec!(1000), dec!(1000)).is_err());
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::DivisionByZero`] for `ΣE_WEA ≤ 0`; [`Error::LossFactorOutOfRange`].
#[doc(alias = "Verlustfaktor")]
#[doc(alias = "KF_V")]
pub fn loss_factor(fed_in_kwh: Decimal, turbines_kwh: Decimal) -> Result<Decimal> {
    let value = num::div(fed_in_kwh, turbines_kwh, "ΣE_WEA", CH)?;
    if value <= Decimal::ZERO || value >= Decimal::ONE {
        return Err(Error::LossFactorOutOfRange { value });
    }
    Ok(value)
}

/// `KF_Bin = KF_LBin × KF_V` (3.2.3.2).
///
/// # Errors
///
/// [`Error::Negative`] for a negative power factor; [`Error::LossFactorOutOfRange`];
/// [`Error::Overflow`].
#[doc(alias = "KF_Bin")]
pub fn correction(power_factor: Decimal, loss_factor: Decimal) -> Result<Decimal> {
    if loss_factor <= Decimal::ZERO || loss_factor >= Decimal::ONE {
        return Err(Error::LossFactorOutOfRange { value: loss_factor });
    }
    num::mul(num::non_negative(power_factor, "KF_LBin")?, loss_factor, CH)
}
