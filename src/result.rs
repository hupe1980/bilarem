//! The result of one rule for one quarter hour: the kWh, the term that bound it, every
//! term of the minimum, the limit and the rule set.

use core::fmt;

use rust_decimal::Decimal;

use crate::error::{Chapter, Result};
use crate::num;
use crate::rule_set::RuleSet;

/// Which term of the formula's minimum decided the result.
///
/// On a tie the term written first in the text's formula is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Binding {
    /// The corrected theoretical output: `KF × P_theo,i` (wind), `P_VZ,ist ÷ G_VZ × G_i`
    /// (solar).
    #[doc(alias = "theoretische Erzeugung")]
    CorrectedTheoretical,
    /// The corrected theoretical output was above the rated power and capped there
    /// ("nicht plausibel", 3.2.2.1, 3.2.4.1).
    #[doc(alias = "Nennleistung")]
    RatedCap,
    /// `P_0`: the last fully measured, unrestricted quarter hour (flat-rate methods).
    LastUnrestricted,
    /// `P_inst`: installed capacity (wind flat-rate).
    #[doc(alias = "installierte Leistung")]
    Installed,
    /// `AF × P_inst`: plant factor times installed capacity (solar flat-rate).
    #[doc(alias = "Anlagenfaktor")]
    PlantFactor,
    /// `P_WR`: inverter power.
    #[doc(alias = "Wechselrichterleistung")]
    Inverter,
    /// `P_mbA,i`: a market-driven adjustment.
    #[doc(alias = "marktbedingte Anpassung")]
    Market,
    /// `P_bean,i`: available power after unavailability.
    #[doc(alias = "beanspruchbare Leistung")]
    Available,
    /// `P_plan,i`: the planned operation (non-fluctuating, exact).
    #[doc(alias = "geplante Fahrweise")]
    Planned,
    /// `P_lim,i`: the limit itself (non-fluctuating flat-rate, positive redispatch).
    #[doc(alias = "Leistungslimitierung")]
    Limit,
}

impl Binding {
    /// A stable ASCII key, the same as its serde name: `corrected_theoretical`,
    /// `rated_cap`, …; the CSV export uses it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::CorrectedTheoretical => "corrected_theoretical",
            Self::RatedCap => "rated_cap",
            Self::LastUnrestricted => "last_unrestricted",
            Self::Installed => "installed",
            Self::PlantFactor => "plant_factor",
            Self::Inverter => "inverter",
            Self::Market => "market",
            Self::Available => "available",
            Self::Planned => "planned",
            Self::Limit => "limit",
        }
    }

    /// The text's symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::CorrectedTheoretical => "KF·P_theo",
            Self::RatedCap => "P_nenn",
            Self::LastUnrestricted => "P_0",
            Self::Installed => "P_inst",
            Self::PlantFactor => "AF·P_inst",
            Self::Inverter => "P_WR",
            Self::Market => "P_mbA",
            Self::Available => "P_bean",
            Self::Planned => "P_plan",
            Self::Limit => "P_lim",
        }
    }
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::CorrectedTheoretical => "corrected theoretical output",
            Self::RatedCap => "rated-power cap",
            Self::LastUnrestricted => "last unrestricted quarter hour",
            Self::Installed => "installed capacity",
            Self::PlantFactor => "plant factor × installed capacity",
            Self::Inverter => "inverter power",
            Self::Market => "market adjustment",
            Self::Available => "available power",
            Self::Planned => "planned operation",
            Self::Limit => "limit",
        };
        write!(f, "{name} ({})", self.symbol())
    }
}

/// One term of a formula's minimum: which, and its value in kW.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Term {
    /// Which term.
    pub binding: Binding,
    /// Its value, kW.
    pub kw: Decimal,
}

impl Term {
    pub(crate) const fn new(binding: Binding, kw: Decimal) -> Self {
        Self { binding, kw }
    }
}

/// How the text clamps a quarter hour's raw value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clamp {
    /// `max{0; …}`: negative redispatch.
    AtLeastZero,
    /// `min{0; …}`: positive redispatch.
    AtMostZero,
}

/// Lost energy of one TR in one quarter hour, and why.
///
/// ```
/// use bilarem::{Binding, wind};
/// use rust_decimal_macros::dec;
///
/// let r = wind::exact(&wind::ExactInputs {
///     theoretical_kw: dec!(2000),
///     correction: wind::Correction::Ratio { actual_kw: dec!(1800), theoretical_kw: dec!(2000) },
///     market_kw: None,
///     available_kw: None,
///     limit_kw: dec!(600),
///     rated_kw: dec!(3000),
/// })?;
/// assert_eq!(r.kwh(), dec!(300));
/// assert_eq!(r.binding(), Binding::CorrectedTheoretical);
/// assert_eq!(r.to_string(), "300 kWh (BilAReM 3.2.2.1): corrected theoretical output (KF·P_theo) 1800 kW − P_lim 600 kW, × ¼ h");
/// # Ok::<(), bilarem::Error>(())
/// ```
#[doc(alias = "Ausfallarbeit")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct QuarterResult {
    kwh: Decimal,
    binding: Binding,
    bound_kw: Decimal,
    terms: Vec<Term>,
    limit_kw: Decimal,
    clamped: bool,
    chapter: crate::error::Chapter,
    rule_set: RuleSet,
}

impl QuarterResult {
    /// `W_A,i = clamp((min(terms) − limit) × ¼ h)`. The first minimal term binds.
    pub(crate) fn from_terms(
        terms: Vec<Term>,
        limit_kw: Decimal,
        clamp: Clamp,
        chapter: Chapter,
    ) -> Result<Self> {
        let bound = terms.iter().copied().reduce(|best, t| if t.kw < best.kw { t } else { best });
        let bound = bound.unwrap_or(Term::new(Binding::Limit, limit_kw));
        Self::from_bound(bound, terms, limit_kw, clamp, chapter)
    }

    /// `W_A,i = clamp((bound − limit) × ¼ h)` with the bound already chosen.
    pub(crate) fn from_bound(
        bound: Term,
        terms: Vec<Term>,
        limit_kw: Decimal,
        clamp: Clamp,
        chapter: Chapter,
    ) -> Result<Self> {
        let raw = num::quarter(num::sub(bound.kw, limit_kw, chapter)?, chapter)?;
        let kwh = match clamp {
            Clamp::AtLeastZero => raw.max(Decimal::ZERO),
            Clamp::AtMostZero => raw.min(Decimal::ZERO),
        };
        Ok(Self {
            kwh,
            binding: bound.binding,
            bound_kw: bound.kw,
            terms,
            limit_kw,
            clamped: kwh != raw,
            chapter,
            rule_set: RuleSet::BilAReM2026,
        })
    }

    /// Lost energy `W_A,i` in kWh, exact (≥ 0 for negative, ≤ 0 for positive redispatch).
    #[must_use]
    pub const fn kwh(&self) -> Decimal {
        self.kwh
    }

    /// Lost energy rounded the one way the crate rounds ([`round_kwh`](crate::round_kwh)).
    #[must_use]
    pub fn rounded_kwh(&self) -> Decimal {
        num::round_kwh(self.kwh)
    }

    /// The term that bound the result.
    #[must_use]
    pub const fn binding(&self) -> Binding {
        self.binding
    }

    /// The binding term's value, kW.
    #[must_use]
    pub const fn bound_kw(&self) -> Decimal {
        self.bound_kw
    }

    /// Every term of the minimum, in the text's order.
    #[must_use]
    pub fn terms(&self) -> &[Term] {
        &self.terms
    }

    /// The limit `P_lim,i` subtracted, kW.
    #[must_use]
    pub const fn limit_kw(&self) -> Decimal {
        self.limit_kw
    }

    /// Whether the text's `max{0; …}` or `min{0; …}` changed the raw value.
    #[must_use]
    pub const fn clamped(&self) -> bool {
        self.clamped
    }

    /// The rule, e.g. BilAReM 3.2.2.1.
    #[must_use]
    pub const fn chapter(&self) -> crate::error::Chapter {
        self.chapter
    }

    /// The rule set.
    #[must_use]
    pub const fn rule_set(&self) -> RuleSet {
        self.rule_set
    }
}

impl fmt::Display for QuarterResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} kWh ({}): {} {} kW − P_lim {} kW, × ¼ h",
            self.kwh.normalize(),
            self.chapter,
            self.binding,
            self.bound_kw.normalize(),
            self.limit_kw.normalize()
        )?;
        if self.clamped {
            f.write_str(", clamped at 0")?;
        }
        Ok(())
    }
}
