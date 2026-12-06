//! The named, dated version of the rules a result was computed under.

use core::fmt;

use jiff::civil::Date;

/// The rule set a result was computed under.
///
/// A new BNetzA decision that changes a rule becomes a new variant with the date from
/// which it applies; a result's numbers never change within a rule set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
#[non_exhaustive]
pub enum RuleSet {
    /// BilAReM, Anlage to BNetzA BK6-23-241 of 07.05.2026 (final text), applying from
    /// 01.07.2026.
    #[default]
    #[cfg_attr(feature = "serde", serde(rename = "BilAReM 2026"))]
    BilAReM2026,
}

impl RuleSet {
    /// The first day the rule set applies.
    #[must_use]
    pub const fn applies_from(self) -> Date {
        match self {
            Self::BilAReM2026 => Date::constant(2026, 7, 1),
        }
    }
}

impl fmt::Display for RuleSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BilAReM2026 => "BilAReM 2026 (BK6-23-241, 07.05.2026)",
        })
    }
}
