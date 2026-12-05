//! Non-fluctuating plants (hydro, biomass, CHP, storage): BilAReM 3.3.

use rust_decimal::Decimal;

use crate::error::{Chapter, Result};
use crate::result::{Binding, Clamp, QuarterResult, Term};
use crate::time::Direction;

const fn clamp(direction: Direction) -> Clamp {
    match direction {
        Direction::Negative => Clamp::AtLeastZero,
        Direction::Positive => Clamp::AtMostZero,
    }
}

/// Lost energy of a non-fluctuating TR in one quarter hour, exact method (BilAReM 3.3.1).
///
/// **Formula**: positive redispatch `min{0; (P_plan,i − P_lim,i) × ¼ h}`, negative
/// `max{0; (P_plan,i − P_lim,i) × ¼ h}`. `P_plan,i` is the planned operation from the
/// ex-ante planning data, already reduced for other impairments (e.g. unplanned
/// unavailability), as the text requires.
///
/// ```
/// use bilarem::{Direction, dispatchable};
/// use rust_decimal_macros::dec;
///
/// // Raised from 400 kW planned to 600 kW: 50 kWh of additional energy (Mehrarbeit).
/// assert_eq!(dispatchable::exact(dec!(400), dec!(600), Direction::Positive)?.kwh(), dec!(-50));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Overflow`](crate::Error::Overflow).
#[doc(alias = "Spitzabrechnung")]
pub fn exact(planned_kw: Decimal, limit_kw: Decimal, direction: Direction) -> Result<QuarterResult> {
    QuarterResult::from_terms(
        vec![Term::new(Binding::Planned, planned_kw)],
        limit_kw,
        clamp(direction),
        Chapter::DISPATCHABLE_EXACT,
    )
}

/// Lost energy of a non-fluctuating TR in one quarter hour, flat-rate method
/// (BilAReM 3.3.2).
///
/// **Formula**: positive redispatch `min{0; (P_0 − min(P_lim,i; P_bean,i)) × ¼ h}`,
/// negative `max{0; (min(P_0; P_bean,i) − P_lim,i) × ¼ h}`: the unavailability sits on
/// the side of the limit going up and on the side of `P_0` coming down.
///
/// ```
/// use bilarem::{Direction, dispatchable};
/// use rust_decimal_macros::dec;
///
/// let r = dispatchable::flat_rate(dec!(1200), Some(dec!(1100)), dec!(300), Direction::Negative)?;
/// assert_eq!(r.kwh(), dec!(200));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Overflow`](crate::Error::Overflow).
#[doc(alias = "Pauschal-Abrechnung")]
pub fn flat_rate(
    last_unrestricted_kw: Decimal,
    available_kw: Option<Decimal>,
    limit_kw: Decimal,
    direction: Direction,
) -> Result<QuarterResult> {
    let ch = Chapter::DISPATCHABLE_FLAT_RATE;
    let p0 = Term::new(Binding::LastUnrestricted, last_unrestricted_kw);
    let available = available_kw.map(|kw| Term::new(Binding::Available, kw));
    match direction {
        Direction::Negative => {
            let terms = core::iter::once(p0).chain(available).collect();
            QuarterResult::from_terms(terms, limit_kw, Clamp::AtLeastZero, ch)
        }
        Direction::Positive => {
            let effective = available_kw.map_or(limit_kw, |a| a.min(limit_kw));
            let terms = [p0, Term::new(Binding::Limit, limit_kw)].into_iter().chain(available).collect();
            QuarterResult::from_bound(p0, terms, effective, Clamp::AtMostZero, ch)
        }
    }
}
