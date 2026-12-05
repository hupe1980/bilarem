//! Checked arithmetic: every operation returns `Error::Overflow` or
//! `Error::DivisionByZero` with the rule's chapter instead of panicking.

use rust_decimal::{Decimal, RoundingStrategy};

use crate::error::{Chapter, Error, Result};

/// A quarter of an hour, in hours: `× ¼ h` turns a quarter-hour mean in kW into kWh.
pub(crate) const QUARTER_HOUR: Decimal = Decimal::from_parts(25, 0, 0, false, 2);

/// Ten per cent: the threshold of the comparison window and day (3.2.2.1, 3.2.4.1).
pub(crate) const TEN_PERCENT: Decimal = Decimal::from_parts(1, 0, 0, false, 1);

pub(crate) fn add(a: Decimal, b: Decimal, chapter: Chapter) -> Result<Decimal> {
    a.checked_add(b).ok_or(Error::Overflow { chapter })
}

pub(crate) fn sub(a: Decimal, b: Decimal, chapter: Chapter) -> Result<Decimal> {
    a.checked_sub(b).ok_or(Error::Overflow { chapter })
}

pub(crate) fn mul(a: Decimal, b: Decimal, chapter: Chapter) -> Result<Decimal> {
    a.checked_mul(b).ok_or(Error::Overflow { chapter })
}

/// `a ÷ b` with a positive divisor; zero or negative is `DivisionByZero` naming `field`.
pub(crate) fn div(a: Decimal, b: Decimal, field: &'static str, chapter: Chapter) -> Result<Decimal> {
    if b <= Decimal::ZERO {
        return Err(Error::DivisionByZero { field, chapter });
    }
    a.checked_div(b).ok_or(Error::Overflow { chapter })
}

/// `kw × ¼ h`, in kWh.
pub(crate) fn quarter(kw: Decimal, chapter: Chapter) -> Result<Decimal> {
    mul(kw, QUARTER_HOUR, chapter)
}

/// Decimals a pro-rata share keeps: 10⁻¹² kWh, nine orders below the settlement rounding
/// and few enough that shares below 10¹⁶ kWh add without losing a digit, so a split sums
/// exactly to its value.
pub(crate) const SHARE_DP: u32 = 12;

/// A pro-rata share cut to [`SHARE_DP`] decimals.
pub(crate) fn share(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(SHARE_DP, RoundingStrategy::MidpointAwayFromZero)
}

/// Sum of values.
pub(crate) fn sum(values: impl IntoIterator<Item = Decimal>, chapter: Chapter) -> Result<Decimal> {
    values.into_iter().try_fold(Decimal::ZERO, |acc, v| add(acc, v, chapter))
}

/// Arithmetic mean; an empty input is `NoSamples`.
pub(crate) fn mean(values: impl IntoIterator<Item = Decimal>, chapter: Chapter) -> Result<Decimal> {
    let mut n: u32 = 0;
    let mut total = Decimal::ZERO;
    for v in values {
        total = add(total, v, chapter)?;
        n = n.checked_add(1).ok_or(Error::Overflow { chapter })?;
    }
    if n == 0 {
        return Err(Error::NoSamples);
    }
    div(total, Decimal::from(n), "count", chapter)
}

/// Refuse a negative value, naming the field.
pub(crate) fn non_negative(value: Decimal, field: &'static str) -> Result<Decimal> {
    if value.is_sign_negative() && !value.is_zero() {
        return Err(Error::Negative { field, value });
    }
    Ok(value)
}

/// The one rounding of the crate: lost energy of a quarter hour to **3 decimals of kWh,
/// half away from zero**.
///
/// The reconciliation series carry kWh with at most 3 decimals (MSCONS AHB 3.2,
/// PI 13022); no document names a rounding mode, so the mode is a convention. Rules
/// never round; this is applied at the edge, once, after the overbuild cap (3.4).
///
/// ```
/// use bilarem::round_kwh;
/// use rust_decimal_macros::dec;
///
/// assert_eq!(round_kwh(dec!(166.6665)), dec!(166.667));
/// assert_eq!(round_kwh(dec!(-0.0005)), dec!(-0.001));
/// ```
#[doc(alias = "Rundung")]
#[must_use]
pub fn round_kwh(kwh: Decimal) -> Decimal {
    kwh.round_dp_with_strategy(3, RoundingStrategy::MidpointAwayFromZero)
}
