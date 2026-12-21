//! BilAReM 2: the balancing models, the assignment to the planned-value model and the
//! financial correction of 2.1.3; BK8-26-001-A: the reimbursement of the balancing the
//! grid operator does not do in the forecast model.

use jiff::ToSpan;
use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::error::{Chapter, Error, Result};
use crate::num;
use crate::time::QuarterHour;

/// Until this day the grid operator does not balance redispatch in the forecast model
/// (2.2).
pub const FORECAST_MODEL_UNTIL: Date = Date::constant(2031, 12, 31);

/// By this day every SR that can improve congestion management in the transmission grid
/// should be in the planned-value model (2.3.1).
pub const MIGRATION_TARGET: Date = Date::constant(2031, 1, 1);

/// How an SR is balanced (BilAReM 2).
#[doc(alias = "Bilanzierungsmodell")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum BalancingModel {
    /// The grid operator balances on the planned operation (2.1).
    #[doc(alias = "Planwertmodell")]
    PlannedValue,
    /// No balancing by the grid operator until 31.12.2031 (2.2).
    #[doc(alias = "Prognosemodell")]
    Forecast,
}

/// Whether `date` can be the effective date of an assignment to the planned-value model:
/// 01.01., 01.04., 01.07. or 01.10. (2.3.2).
///
/// ```
/// use bilarem::balancing::is_effective_date;
/// use jiff::civil::date;
///
/// assert!(is_effective_date(date(2027, 7, 1)));
/// assert!(!is_effective_date(date(2027, 2, 1)));
/// ```
#[must_use]
pub fn is_effective_date(date: Date) -> bool {
    date.day() == 1 && matches!(date.month(), 1 | 4 | 7 | 10)
}

/// The first effective date on or after `date`.
///
/// # Errors
///
/// [`Error::TimeOutOfRange`].
pub fn next_effective_date(date: Date) -> Result<Date> {
    let mut d = date.first_of_month();
    if d < date {
        d = d.checked_add(1.month()).map_err(|_| Error::TimeOutOfRange)?;
    }
    while !is_effective_date(d) {
        d = d.checked_add(1.month()).map_err(|_| Error::TimeOutOfRange)?;
    }
    Ok(d)
}

/// The grid operator's notice assigning an SR to the planned-value model (2.3.2).
#[doc(alias = "Zuordnungsmitteilung")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AssignmentNotice {
    /// The SR's model when the notice is given.
    pub current: BalancingModel,
    /// The day the notice was given.
    pub given_on: Date,
    /// The day the assignment takes effect.
    pub effective_on: Date,
}

impl AssignmentNotice {
    /// Check the notice against 2.3.2: one way only, on a quarter start, at least six
    /// months ahead. (A new SR is assigned with its commissioning instead:
    /// [`new_sr_notice_due`](crate::deadlines::new_sr_notice_due).)
    ///
    /// ```
    /// use bilarem::balancing::{AssignmentNotice, BalancingModel};
    /// use jiff::civil::date;
    ///
    /// let n = AssignmentNotice { current: BalancingModel::Forecast, given_on: date(2026, 8, 15), effective_on: date(2027, 1, 1) };
    /// let err = n.validate().unwrap_err();
    /// assert!(err.to_string().contains("2027-04-01")); // the earliest admissible date
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::NoReturnToForecast`], [`Error::NotEffectiveDate`],
    /// [`Error::NoticeTooShort`], [`Error::TimeOutOfRange`].
    pub fn validate(&self) -> Result<()> {
        if self.current == BalancingModel::PlannedValue {
            return Err(Error::NoReturnToForecast);
        }
        if !is_effective_date(self.effective_on) {
            return Err(Error::NotEffectiveDate {
                date: self.effective_on,
                next: next_effective_date(self.effective_on)?,
            });
        }
        let notice = self.given_on.checked_add(6.months()).map_err(|_| Error::TimeOutOfRange)?;
        if self.effective_on < notice {
            return Err(Error::NoticeTooShort {
                effective_on: self.effective_on,
                earliest: next_effective_date(notice)?,
            });
        }
        Ok(())
    }
}

/// The financial correction of one quarter hour in the planned-value model (2.1.3), €.
///
/// **Formula**: `Korr_fin,i = (W_A,i − W_Ausgl,i) ÷ 1000 × ID-AEP_i`, signed: positive
/// raises the operator's claim. Applies to fluctuating plants in the planned-value model;
/// the price is the ID-AEP, or the ID1 index where no ID-AEP was published. Unrounded:
/// rounding to cents is the invoice's.
///
/// ```
/// use bilarem::balancing::financial_correction;
/// use rust_decimal_macros::dec;
///
/// assert_eq!(financial_correction(dec!(1200), dec!(1000), dec!(80))?, dec!(16));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::Overflow`].
#[doc(alias = "finanzieller Korrekturbetrag")]
#[doc(alias = "Korr_fin")]
pub fn financial_correction(
    lost_kwh: Decimal,
    balanced_kwh: Decimal,
    price_eur_mwh: Decimal,
) -> Result<Decimal> {
    let ch = Chapter::FINANCIAL_CORRECTION;
    num::div(
        num::mul(num::sub(lost_kwh, balanced_kwh, ch)?, price_eur_mwh, ch)?,
        Decimal::ONE_THOUSAND,
        "1000",
        ch,
    )
}

/// The overhead flat rate of the reimbursement, 1.35 €/MWh (BK8-26-001-A 2.6).
#[doc(alias = "Overheadkosten-Pauschale")]
pub const OVERHEAD_EUR_MWH: Decimal = Decimal::from_parts(135, 0, 0, false, 2);

/// The two prices of one quarter hour that make the mixed price, €/MWh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Prices {
    /// The ID-AEP of the transmission system operators, or the ID1 index where no ID-AEP
    /// could be determined (reasons, Rn. 107).
    pub id_aep_eur_mwh: Decimal,
    /// The reBAP, the imbalance price.
    pub rebap_eur_mwh: Decimal,
}

impl Prices {
    /// The mixed price: 72.5 % ID-AEP and 27.5 % reBAP (BK8-26-001-A 2.3), €/MWh,
    /// signed and unrounded.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`].
    #[doc(alias = "Mischpreis")]
    pub fn mixed_eur_mwh(&self) -> Result<Decimal> {
        let ch = Chapter::REIMBURSEMENT;
        let id_aep = num::mul(self.id_aep_eur_mwh, Decimal::from_parts(725, 0, 0, false, 3), ch)?;
        let rebap = num::mul(self.rebap_eur_mwh, Decimal::from_parts(275, 0, 0, false, 3), ch)?;
        num::add(id_aep, rebap, ch)
    }
}

/// The reimbursement of one quarter hour for the balancing the grid operator did not do,
/// in the forecast model (BK8-26-001-A 2), €.
///
/// **Formula**: `W_A,i ÷ 1000 × (Mischpreis_i + 1.35)`, the mixed price from
/// [`Prices::mixed_eur_mwh`]. Signed (2.4): positive, the grid operator pays the plant
/// operator; negative, the other way. Unrounded: rounding to cents is the invoice's.
/// Pass the settled lost energy of the quarter hour
/// ([`QuarterResult::rounded_kwh`](crate::QuarterResult::rounded_kwh)).
///
/// ```
/// use bilarem::balancing::{Prices, reimbursement};
/// use rust_decimal_macros::dec;
///
/// let q = "2027-03-01T10:00+01:00".parse()?;
/// let prices = Prices { id_aep_eur_mwh: dec!(80), rebap_eur_mwh: dec!(120) };
/// assert_eq!(prices.mixed_eur_mwh()?, dec!(91));
/// assert_eq!(reimbursement(q, dec!(1000), prices)?, dec!(92.35));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::ReimbursementNotInForce`] for a quarter hour before 01.01.2027 or after
/// 31.12.2031 (Berlin); [`Error::Overflow`].
#[doc(alias = "Aufwendungsersatz")]
pub fn reimbursement(quarter: QuarterHour, lost_kwh: Decimal, prices: Prices) -> Result<Decimal> {
    let date = quarter.berlin_date();
    if date < Date::constant(2027, 1, 1) || date > Date::constant(2031, 12, 31) {
        return Err(Error::ReimbursementNotInForce { date });
    }
    let ch = Chapter::REIMBURSEMENT;
    let price = num::add(prices.mixed_eur_mwh()?, OVERHEAD_EUR_MWH, ch)?;
    num::div(num::mul(lost_kwh, price, ch)?, Decimal::ONE_THOUSAND, "1000", ch)
}
