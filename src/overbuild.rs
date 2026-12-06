//! BilAReM 3.4: the connection capacity caps the lost energy of all TRs behind one grid
//! location (Netzlokation).

use rust_decimal::Decimal;

use crate::error::{Chapter, Error, Result};
use crate::num;

const CH: Chapter = Chapter::OVERBUILD;

/// One TR behind the grid location in one quarter hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Part {
    /// Its lost energy from 3.2 or 3.3, kWh.
    pub lost_kwh: Decimal,
    /// Its installed capacity, kW (≥ 0): the key of the cut.
    pub installed_kw: Decimal,
}

/// The capped lost energy of the TRs, in the order given.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Capped {
    /// Lost energy per TR after the cut, kWh; sums exactly to the cap when cut.
    pub parts: Vec<Decimal>,
    /// `P_anschl × ¼ h − feed-in`, at least 0, kWh.
    pub cap_kwh: Decimal,
    /// What was cut, kWh (0 if the sum was within the cap).
    pub excess_kwh: Decimal,
}

/// Cap the lost energy of the TRs behind one grid location (BilAReM 3.4).
///
/// **Rule**: if the sum exceeds `P_anschl × ¼ h − feed-in over the grid location`, the
/// excess is cut from the TRs pro rata to installed capacity ("jedenfalls sachgerecht"). A
/// TR is not cut below zero: its share goes to the others, pro rata again. TRs with
/// lost energy ≤ 0 are not cut. Shares are split as [`pro_rata`](crate::split::pro_rata)
/// splits, so the parts sum exactly to the cap.
///
/// ```
/// use bilarem::overbuild::{self, Part};
/// use rust_decimal_macros::dec;
///
/// let parts = [Part { lost_kwh: dec!(10), installed_kw: dec!(3000) }, Part { lost_kwh: dec!(200), installed_kw: dec!(1000) }];
/// let capped = overbuild::cap(&parts, dec!(400), dec!(0))?;
/// assert_eq!(capped.parts, vec![dec!(0), dec!(100)]);
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Negative`] for a negative connection or installed capacity;
/// [`Error::DivisionByZero`] if the TRs to cut have no installed capacity;
/// [`Error::Overflow`].
#[doc(alias = "Überbauung")]
#[doc(alias = "Anschlussleistung")]
pub fn cap(parts: &[Part], connection_kw: Decimal, fed_in_kwh: Decimal) -> Result<Capped> {
    let connection = num::non_negative(connection_kw, "connection_kw")?;
    for p in parts {
        num::non_negative(p.installed_kw, "installed_kw")?;
    }
    let cap_kwh = num::sub(num::quarter(connection, CH)?, fed_in_kwh, CH)?.max(Decimal::ZERO);
    let mut out: Vec<Decimal> = parts.iter().map(|p| p.lost_kwh).collect();
    let total = num::sum(out.iter().copied(), CH)?;
    if total <= cap_kwh {
        return Ok(Capped { parts: out, cap_kwh, excess_kwh: Decimal::ZERO });
    }
    let excess_kwh = num::sub(total, cap_kwh, CH)?;
    let mut active: Vec<usize> =
        (0..parts.len()).filter(|&i| out.get(i).is_some_and(|w| *w > Decimal::ZERO)).collect();
    let mut remaining = excess_kwh;
    // Each round either finishes or retires at least one TR at zero.
    for _ in 0..=parts.len() {
        let weights: Vec<Decimal> =
            active.iter().map(|&i| parts.get(i).map_or(Decimal::ZERO, |p| p.installed_kw)).collect();
        let shares = crate::split::pro_rata(remaining, crate::split::SplitKey::InstalledCapacity, &weights)
            .map_err(|e| match e {
                Error::NoWeights => Error::DivisionByZero { field: "Σ P_inst", chapter: CH },
                other => other,
            })?
            .parts;
        let current = |i: usize| out.get(i).copied().unwrap_or_default();
        let to_zero: Vec<usize> =
            active.iter().zip(&shares).filter(|&(&i, s)| *s > current(i)).map(|(&i, _)| i).collect();
        if to_zero.is_empty() {
            for (&i, s) in active.iter().zip(&shares) {
                if let Some(w) = out.get_mut(i) {
                    *w = num::sub(*w, *s, CH)?;
                }
            }
            break;
        }
        for i in to_zero {
            if let Some(w) = out.get_mut(i) {
                remaining = num::sub(remaining, *w, CH)?;
                *w = Decimal::ZERO;
            }
            active.retain(|&a| a != i);
        }
    }
    Ok(Capped { parts: out, cap_kwh, excess_kwh })
}
