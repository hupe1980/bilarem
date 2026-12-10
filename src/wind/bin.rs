//! The Wind-Bin method of BilAReM 3.2.3.2: correction factors per wind-speed bin.
//!
//! `KF_Bin = KF_LBin × KF_V`, applied as [`Correction::Bin`](super::Correction::Bin) in
//! [`exact`](super::exact). Offshore operators elect it by 30.11. of the year before
//! ([`Method::WindBin`](crate::method::Method::WindBin)).
//!
//! From a month's value pairs to the correction factor: [`stats`] groups the pairs,
//! [`Factors`] holds one `KF_LBin` per bin, [`Sources::resolve`] finds the one of a
//! quarter hour, [`correction`] multiplies it with the [`loss_factor`].

use core::fmt;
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

/// A wind-speed bin of 0.5 m/s centred on a multiple of 0.5 m/s (DIN EN 61400-12-1),
/// numbered from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Bin(u32);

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
            .to_u32()
            .map(Self)
            .ok_or(Error::Overflow { chapter: CH })
    }

    /// The bin with this index, e.g. 15 for 7.5 m/s.
    #[must_use]
    pub const fn from_index(index: u32) -> Self {
        Self(index)
    }

    /// The bin's index: its centre in half metres per second.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }

    /// The bin's centre, m/s.
    #[must_use]
    pub fn centre_ms(self) -> Decimal {
        Decimal::from(self.0).checked_mul(HALF).unwrap_or(Decimal::MAX)
    }
}

/// `bin 15 (7.5 m/s)`.
impl fmt::Display for Bin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bin {} ({:.1} m/s)", self.0, self.centre_ms())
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
/// [`Error::NotPositive`] for `minutes_per_sample` of 0; [`Error::Negative`] for a negative
/// speed or rating; [`Error::Overflow`].
pub fn stats(
    samples: &[Sample],
    minutes_per_sample: u32,
    curve: &CertifiedCurve,
    rated_kw: Decimal,
) -> Result<Vec<BinStats>> {
    if minutes_per_sample == 0 {
        return Err(Error::NotPositive { field: "minutes_per_sample" });
    }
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

/// The valid power factors `KF_LBin` of one TR: one per bin, none below 0 (3.2.3.2).
///
/// A set is checked once, when it is built, from code or from JSON: a bin given twice or a
/// negative factor is refused, whatever the order of the list. 0 and factors above 1 are
/// valid.
///
/// A month's factors stay valid "für entsprechende Monate in den nächsten zwei
/// Folgejahren": July 2027's serve July 2028 and July 2029 too.
///
/// ```
/// use bilarem::wind::bin::{Bin, Factors};
/// use rust_decimal_macros::dec;
///
/// let bin = Bin::of(dec!(5))?;
/// let july = Factors::new([(bin, dec!(0.95))])?;
/// assert_eq!(july.get(bin), Some(dec!(0.95)));
///
/// let err = Factors::new([(bin, dec!(0.8)), (bin, dec!(1.2))]).unwrap_err();
/// assert!(err.to_string().starts_with("bin 10 (5.0 m/s) has more than one power factor"));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// As JSON (feature `serde`) a set is a list: `[{"bin": 10, "factor": "0.95"}]`.
#[doc(alias = "Leistungsfaktoren")]
#[doc(alias = "KF_LBin")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "Vec<Entry>", into = "Vec<Entry>"))]
pub struct Factors(BTreeMap<Bin, Decimal>);

/// One bin of [`Factors`] as JSON. A list, not an object keyed by bin: a JSON reader keeps
/// the last of two equal keys without a word.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    bin: Bin,
    factor: Decimal,
}

#[cfg(feature = "serde")]
impl TryFrom<Vec<Entry>> for Factors {
    type Error = Error;

    fn try_from(entries: Vec<Entry>) -> Result<Self> {
        Self::new(entries.into_iter().map(|e| (e.bin, e.factor)))
    }
}

#[cfg(feature = "serde")]
impl From<Factors> for Vec<Entry> {
    fn from(factors: Factors) -> Self {
        factors.iter().map(|(bin, factor)| Entry { bin, factor }).collect()
    }
}

impl Factors {
    /// A set from pairs of bin and `KF_LBin`, in any order.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateBin`]; [`Error::NegativeBinFactor`]. The lowest bin at fault is
    /// named.
    pub fn new(factors: impl IntoIterator<Item = (Bin, Decimal)>) -> Result<Self> {
        let mut entries: Vec<(Bin, Decimal)> = factors.into_iter().collect();
        // Sorted, so the same list gives the same error in every order.
        entries.sort_unstable();
        let mut map = BTreeMap::new();
        for (bin, value) in entries {
            if value < Decimal::ZERO {
                return Err(Error::NegativeBinFactor { bin, value });
            }
            if map.insert(bin, value).is_some() {
                return Err(Error::DuplicateBin { bin });
            }
        }
        Ok(Self(map))
    }

    /// The valid bins of a period's [`stats`]; an underfilled bin is left out.
    ///
    /// # Errors
    ///
    /// As [`Factors::new`]; a bin listed twice is refused even if only one entry is valid.
    pub fn from_stats(stats: &[BinStats]) -> Result<Self> {
        let mut bins: Vec<Bin> = stats.iter().map(|s| s.bin).collect();
        bins.sort_unstable();
        if let Some(&[bin, _]) = bins.windows(2).find(|w| matches!(w, [a, b] if a == b)) {
            return Err(Error::DuplicateBin { bin });
        }
        Self::new(stats.iter().filter_map(|s| s.factor.map(|f| (s.bin, f))))
    }

    /// Substitute 3, "Mittelwert zwölf Monate vor dem relevanten Monat", read as the mean of
    /// the monthly **factors**: per bin, over those of the twelve months in which it is
    /// valid. A month without data is an empty set.
    ///
    /// Other reading: the mean over the **value pairs** of the twelve months. Pass them all
    /// to one [`stats`] call and its result to [`Factors::from_stats`]. The text does not
    /// decide between the two; agree on one with the other party.
    ///
    /// ```
    /// use bilarem::wind::bin::{Bin, Factors};
    /// use rust_decimal_macros::dec;
    ///
    /// let bin = Bin::of(dec!(5))?;
    /// let mut months: [Factors; 12] = Default::default();
    /// months[0] = Factors::new([(bin, dec!(0.8))])?;
    /// months[6] = Factors::new([(bin, dec!(0.9))])?;
    /// assert_eq!(Factors::twelve_month_mean(&months)?.get(bin), Some(dec!(0.85)));
    /// # Ok::<(), bilarem::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`].
    #[doc(alias = "Mittelwert zwölf Monate")]
    pub fn twelve_month_mean(months: &[Self; 12]) -> Result<Self> {
        let mut groups: BTreeMap<Bin, Vec<Decimal>> = BTreeMap::new();
        for (bin, factor) in months.iter().flat_map(Self::iter) {
            groups.entry(bin).or_default().push(factor);
        }
        let means = groups.into_iter().map(|(bin, factors)| Ok((bin, num::mean(factors, CH)?)));
        Ok(Self(means.collect::<Result<_>>()?))
    }

    /// The factor of a bin, `None` if the bin is not valid in this period.
    #[must_use]
    pub fn get(&self, bin: Bin) -> Option<Decimal> {
        self.0.get(&bin).copied()
    }

    /// Bins and factors, by ascending bin.
    pub fn iter(&self) -> impl Iterator<Item = (Bin, Decimal)> + '_ {
        self.0.iter().map(|(&bin, &factor)| (bin, factor))
    }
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

/// The factors a quarter hour's `KF_LBin` is taken from: the measure's month and its
/// substitutes, in the order the text prescribes ("Reihenfolge einhalten", 3.2.3.2).
///
/// ```
/// use bilarem::wind::CertifiedCurve;
/// use bilarem::wind::bin::{Bin, BinSource, Factors, Sources};
/// use rust_decimal_macros::dec;
///
/// let curve = CertifiedCurve::new(&[(dec!(3), dec!(0)), (dec!(12), dec!(3000))], dec!(3), dec!(25))?;
/// // No valid bin at 5 m/s this month, one in the month before.
/// let sources = Sources {
///     month: Factors::new([(Bin::of(dec!(7.5))?, dec!(0.97))])?,
///     previous_month: Factors::new([(Bin::of(dec!(5))?, dec!(0.95))])?,
///     ..Sources::default()
/// };
/// let found = sources.resolve(dec!(5.1), &curve)?;
/// assert_eq!((found.factor, found.source), (dec!(0.95), BinSource::PreviousMonth));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// As JSON (feature `serde`) all four are required: a source without factors is `[]`.
#[doc(alias = "Ersatzwerte")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Sources {
    /// The measure's month.
    pub month: Factors,
    /// Substitute 1: the month before ("Vormonat").
    #[doc(alias = "Vormonat")]
    pub previous_month: Factors,
    /// Substitute 2: the month after ("Folgemonat").
    #[doc(alias = "Folgemonat")]
    pub following_month: Factors,
    /// Substitute 3: the twelve months before the measure's month, by either reading of
    /// [`Factors::twelve_month_mean`].
    pub twelve_month_mean: Factors,
}

impl Sources {
    /// `KF_LBin` for a quarter hour's wind speed (3.2.3.2).
    ///
    /// **Rule**: 1 outside cut-in/cut-out; else the first source that has the bin; else 1.
    ///
    /// # Errors
    ///
    /// [`Error::Negative`] for a negative speed; [`Error::Overflow`].
    pub fn resolve(&self, speed_ms: Decimal, curve: &CertifiedCurve) -> Result<BinFactor> {
        let bin = Bin::of(speed_ms)?;
        if !curve.covers(speed_ms) {
            return Ok(BinFactor { bin, factor: Decimal::ONE, source: BinSource::OutsideCurve });
        }
        let (factor, source) = [
            (&self.month, BinSource::Month),
            (&self.previous_month, BinSource::PreviousMonth),
            (&self.following_month, BinSource::FollowingMonth),
            (&self.twelve_month_mean, BinSource::TwelveMonthMean),
        ]
        .into_iter()
        .find_map(|(factors, source)| factors.get(bin).map(|f| (f, source)))
        .unwrap_or((Decimal::ONE, BinSource::Default));
        Ok(BinFactor { bin, factor, source })
    }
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
