//! BilAReM 3.1: the value of the power limitation `P_lim,i`.

use rust_decimal::Decimal;

use crate::time::Direction;

/// How `P_lim,i` of one quarter hour is determined (BilAReM 3.1).
///
/// All values are quarter-hour means in kW.
///
/// ```
/// use bilarem::{Direction, limit::Limit};
/// use rust_decimal_macros::dec;
///
/// // Request case, curtailed to 500 kW, the plant fed in 300 kW: P_lim = max{300; 500}.
/// let lim = Limit::Request { actual_kw: dec!(300), instructed_kw: dec!(500) };
/// assert_eq!(lim.value_kw(Direction::Negative), dec!(500));
/// ```
#[doc(alias = "Leistungslimitierung")]
#[doc(alias = "P_lim")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, tag = "case", rename_all = "snake_case"))]
pub enum Limit {
    /// The operator was asked to adapt (Aufforderungsfall): positive redispatch
    /// `min{P_ist; P_min}`, negative `max{P_ist; P_max}`.
    #[doc(alias = "Aufforderungsfall")]
    Request {
        /// `P_ist,i`: actual mean, kW.
        actual_kw: Decimal,
        /// `P_min,i` (positive) or `P_max,i` (negative) from the instruction, kW.
        instructed_kw: Decimal,
    },
    /// The grid operator steered the plant itself (Duldungsfall): `P_ist`.
    #[doc(alias = "Duldungsfall")]
    Toleration {
        /// `P_ist,i`: actual mean, kW.
        actual_kw: Decimal,
    },
    /// Reference-profile method, and measures fixing a value both ways (beidseitige
    /// Fixierung): the instruction itself.
    #[doc(alias = "Referenzprofilverfahren")]
    #[doc(alias = "beidseitige Fixierung")]
    ReferenceProfile {
        /// `P_min,i` or `P_max,i`, kW.
        instructed_kw: Decimal,
    },
}

impl Limit {
    /// `P_lim,i` in kW for a measure in `direction`.
    #[must_use]
    pub fn value_kw(self, direction: Direction) -> Decimal {
        match self {
            Self::Request { actual_kw, instructed_kw } => match direction {
                Direction::Positive => actual_kw.min(instructed_kw),
                Direction::Negative => actual_kw.max(instructed_kw),
            },
            Self::Toleration { actual_kw } => actual_kw,
            Self::ReferenceProfile { instructed_kw } => instructed_kw,
        }
    }
}
