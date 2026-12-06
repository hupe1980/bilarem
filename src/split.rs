//! BilAReM 3 and 3.1: a market-location value split onto its TRs (§ 24 Abs. 3 S. 2 EEG
//! 2023 applied accordingly), by the key the text names for the case.

use core::fmt;

use rust_decimal::Decimal;

use crate::error::{Chapter, Error, Result};
use crate::num;

/// The key of a split. The text names it per case: wind by Referenzertrag or
/// Standortertrag (3.1 `P_ist`, 3.2.2.1 `P_mbA`), solar and everything else by installed
/// capacity, `P_0` always by installed capacity (3.2.2.3, 3.3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum SplitKey {
    /// Reference yield (§ 36h EEG 2023).
    #[doc(alias = "Referenzertrag")]
    ReferenceYield,
    /// Site yield.
    #[doc(alias = "Standortertrag")]
    SiteYield,
    /// Installed capacity.
    #[doc(alias = "installierte Leistung")]
    InstalledCapacity,
}

impl fmt::Display for SplitKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ReferenceYield => "reference yield (Referenzertrag)",
            Self::SiteYield => "site yield (Standortertrag)",
            Self::InstalledCapacity => "installed capacity (installierte Leistung)",
        })
    }
}

/// A split value: the key and the parts, in the order of the weights.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Split {
    /// The key used.
    pub key: SplitKey,
    /// The parts; they sum exactly to the value.
    pub parts: Vec<Decimal>,
}

/// Split `value` pro rata to `weights` under `key`.
///
/// Each part is `value × weight ÷ Σ weights`, kept to 10⁻¹² kWh; the largest weight (the
/// first, on a tie) takes `value − Σ others`, so the parts sum exactly to `value`. Unavailability
/// is the caller's to reflect in the weights, as the text requires.
///
/// ```
/// use bilarem::split::{self, SplitKey};
/// use rust_decimal_macros::dec;
///
/// let s = split::pro_rata(dec!(100), SplitKey::InstalledCapacity, &[dec!(1), dec!(1), dec!(1)])?;
/// assert_eq!(s.parts.iter().sum::<rust_decimal::Decimal>(), dec!(100));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Negative`] for a negative weight; [`Error::NoWeights`] if the weights sum to
/// zero; [`Error::Overflow`].
#[doc(alias = "Aufteilung")]
pub fn pro_rata(value: Decimal, key: SplitKey, weights: &[Decimal]) -> Result<Split> {
    let ch = Chapter::LOST_ENERGY;
    for &w in weights {
        num::non_negative(w, "weight")?;
    }
    let total = num::sum(weights.iter().copied(), ch)?;
    if total <= Decimal::ZERO {
        return Err(Error::NoWeights);
    }
    let largest = weights
        .iter()
        .enumerate()
        .fold(0, |best, (i, w)| if weights.get(best).is_some_and(|b| w > b) { i } else { best });
    let mut parts = Vec::with_capacity(weights.len());
    let mut others = Decimal::ZERO;
    for (i, &w) in weights.iter().enumerate() {
        if i == largest {
            parts.push(Decimal::ZERO);
            continue;
        }
        let share = num::share(num::div(num::mul(value, w, ch)?, total, "Σ weights", ch)?);
        others = num::add(others, share, ch)?;
        parts.push(share);
    }
    if let Some(p) = parts.get_mut(largest) {
        *p = num::sub(value, others, ch)?;
    }
    Ok(Split { key, parts })
}
