//! Which method applies to a TR on a day: BilAReM 3.2.1 (fluctuating), 3.2.3.1 (offshore,
//! Wind-Bin) and 3.3 (non-fluctuating). Nothing is inferred silently: a method the text
//! does not admit is refused with the reason.

use core::fmt;

use jiff::ToSpan;
use jiff::civil::Date;

use crate::balancing::BalancingModel;
use crate::error::{Error, Result};
use crate::rule_set::RuleSet;
use crate::time::PlantKind;

/// The last day of the transitional flat-rate method for fluctuating TRs (3.2.1).
pub const FLAT_RATE_UNTIL: Date = Date::constant(2028, 12, 31);

/// A settlement method ("Abrechnungsvariante").
#[doc(alias = "Abrechnungsvariante")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum Method {
    /// Measured weather at the TR (fluctuating) or ex-ante planning data
    /// (non-fluctuating).
    #[doc(alias = "Spitzabrechnung")]
    Exact,
    /// Weather from a provider or a reference plant (fluctuating only).
    #[doc(alias = "vereinfachte Spitzabrechnung")]
    Simplified,
    /// The last quarter hour carried forward, or the plant factor (solar).
    #[doc(alias = "Pauschal-Abrechnung")]
    #[doc(alias = "Pauschalabrechnung")]
    FlatRate,
    /// The exact method with Wind-Bin correction factors (offshore, 3.2.3.2).
    #[doc(alias = "Wind-Bin-Verfahren")]
    WindBin,
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Exact => "exact method (Spitzabrechnung)",
            Self::Simplified => "simplified method (vereinfachte Spitzabrechnung)",
            Self::FlatRate => "flat-rate method (Pauschal-Abrechnung)",
            Self::WindBin => "Wind-Bin method (Wind-Bin-Verfahren)",
        })
    }
}

/// Whether and since when the TR's feed-in is metered per quarter hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum Metering {
    /// Not metered per quarter hour, and not required to be.
    None,
    /// Metered per quarter hour since this day.
    Since(Date),
}

/// What the method rules read about a TR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Facts {
    /// The kind of plant.
    pub kind: PlantKind,
    /// The SR's balancing model.
    pub model: BalancingModel,
    /// Quarter-hour metering of the feed-in.
    pub metering: Metering,
    /// The TR was in the flat-rate method of BK6-20-059 when BK6-23-241 was published.
    pub flat_rate_at_publication: bool,
    /// Suitable weather data are measured at the TR (closes the simplified method).
    pub weather_measured_at_tr: bool,
    /// The Wind-Bin factors are determined and agreed with the grid operator (3.2.3.1).
    pub wind_bin_factors_agreed: bool,
    /// Non-fluctuating, forecast model: correct ex-ante data are sent and the grid
    /// operator assigned the exact method on request (3.3).
    pub exact_on_request: bool,
}

/// An operator's election of a method.
#[doc(alias = "Festlegung")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case"))]
pub enum Election {
    /// The yearly election, by 30.11. for the following calendar year.
    Annual {
        /// The method elected.
        method: Method,
        /// The day it was declared.
        declared_on: Date,
    },
    /// The initial assignment at the start of a month: a new or substantially changed TR,
    /// a new operator or a new balance-responsible party.
    #[doc(alias = "initiale Zuordnung")]
    Initial {
        /// The method.
        method: Method,
        /// The first day it applies (a first of a month).
        from: Date,
    },
}

impl Election {
    /// The method elected.
    #[must_use]
    pub const fn method(self) -> Method {
        match self {
            Self::Annual { method, .. } | Self::Initial { method, .. } => method,
        }
    }

    /// The first day the election applies.
    ///
    /// An annual election declared by 30.11. applies from 1 January of the next year; a
    /// later one from 1 January of the year after.
    ///
    /// ```
    /// use bilarem::method::{Election, Method};
    /// use jiff::civil::date;
    ///
    /// let late = Election::Annual { method: Method::Exact, declared_on: date(2028, 12, 1) };
    /// assert_eq!(late.effective_from()?, date(2030, 1, 1));
    /// # Ok::<(), bilarem::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::NotFirstOfMonth`] for an initial assignment not on a first of a month;
    /// [`Error::TimeOutOfRange`].
    pub fn effective_from(self) -> Result<Date> {
        match self {
            Self::Annual { declared_on, .. } => {
                let year = declared_on.year();
                let deadline = Date::new(year, 11, 30).map_err(|_| Error::TimeOutOfRange)?;
                let offset: i16 = if declared_on <= deadline { 1 } else { 2 };
                let effective = year.checked_add(offset).ok_or(Error::TimeOutOfRange)?;
                Date::new(effective, 1, 1).map_err(|_| Error::TimeOutOfRange)
            }
            Self::Initial { from, .. } => {
                if from.day() == 1 {
                    Ok(from)
                } else {
                    Err(Error::NotFirstOfMonth { date: from })
                }
            }
        }
    }
}

/// Why a method applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Reason {
    /// The operator's election in force since this day.
    Elected(Date),
    /// No election: the simplified method (3.2.1).
    Default,
    /// No election: the TR stays in the flat-rate method until 31.12.2028 (3.2.1).
    FlatRateGrandfathered,
    /// Fluctuating, forecast model, no quarter-hour metering: flat-rate (3.2.1).
    NoQuarterHourMetering,
    /// Metered, but the switch takes effect only at the end of this 31.12. (3.2.1).
    MeteringSwitchPending(Date),
    /// Non-fluctuating, planned-value model: exact (3.3).
    PlannedValueModel,
    /// Non-fluctuating, forecast model: flat-rate (3.3).
    ForecastModel,
    /// Non-fluctuating, forecast model, exact on request with correct ex-ante data (3.3).
    ExactOnRequest,
}

/// The method that applies on a day, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Applicable {
    /// The method.
    pub method: Method,
    /// Why.
    pub reason: Reason,
}

/// The end of the flat-rate method after quarter-hour metering arrives (3.2.1): "mit einer
/// Frist von drei Monaten zum Ablauf des nächsten 31.12.".
///
/// The three months run from the day metering starts (§§ 187, 188 BGB): from 01.10. they
/// end on 31.12. of the same year, from 02.10. on 01.01., so the switch moves a year.
///
/// ```
/// use bilarem::method::flat_rate_switch_end;
/// use jiff::civil::date;
///
/// assert_eq!(flat_rate_switch_end(date(2029, 10, 1))?, date(2029, 12, 31));
/// assert_eq!(flat_rate_switch_end(date(2029, 10, 2))?, date(2030, 12, 31));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::TimeOutOfRange`].
pub fn flat_rate_switch_end(metered_since: Date) -> Result<Date> {
    let notice_end = metered_since
        .checked_add(3.months())
        .and_then(|d| d.yesterday())
        .map_err(|_| Error::TimeOutOfRange)?;
    Date::new(notice_end.year(), 12, 31).map_err(|_| Error::TimeOutOfRange)
}

fn admissible(
    facts: &Facts,
    method: Method,
    election: Option<Election>,
    day: Date,
) -> core::result::Result<(), &'static str> {
    use BalancingModel::{Forecast, PlannedValue};
    if !facts.kind.is_fluctuating() {
        return match method {
            Method::Exact if facts.model == PlannedValue || facts.exact_on_request => Ok(()),
            Method::Exact => Err(
                "in the forecast model, exact needs correct ex-ante data and the grid operator's assignment (3.3)",
            ),
            Method::FlatRate if facts.model == Forecast => Ok(()),
            Method::FlatRate => Err("TRs in the planned-value model are settled exactly (3.3)"),
            Method::Simplified | Method::WindBin => Err("only for wind and solar (3.2.1, 3.2.3.1)"),
        };
    }
    match method {
        Method::Exact => Ok(()),
        Method::Simplified if facts.weather_measured_at_tr => {
            Err("the simplified method requires that no suitable weather data are measured at the TR (3.2.1)")
        }
        Method::Simplified => Ok(()),
        Method::FlatRate if facts.model == PlannedValue => {
            Err("TRs in the planned-value model are settled exactly or simplified (3.2.1)")
        }
        Method::FlatRate if !facts.flat_rate_at_publication => {
            Err("only TRs in the flat-rate method when BK6-23-241 was published may choose it (3.2.1)")
        }
        Method::FlatRate if day > FLAT_RATE_UNTIL => Err("the flat-rate method ended on 31.12.2028 (3.2.1)"),
        Method::FlatRate => Ok(()),
        Method::WindBin if facts.kind != PlantKind::WindOffshore => Err("only for offshore wind (3.2.3.1)"),
        Method::WindBin if !facts.wind_bin_factors_agreed => {
            Err("the bin factors must be determined and agreed with the grid operator first (3.2.3.1)")
        }
        Method::WindBin if matches!(election, Some(Election::Initial { .. })) => {
            Err("Wind-Bin is elected by 30.11. of the year before, for the whole calendar year (3.2.3.1)")
        }
        Method::WindBin => Ok(()),
    }
}

/// The election that decides on `day`: the one with the latest effective day. Two that name
/// different methods for that day have no order in the text, so they are refused; of two
/// that name the same, the annual one counts, the only form that admits Wind-Bin.
fn in_force(elections: &[Election], day: Date) -> Result<Option<(Date, Election)>> {
    let mut started = Vec::with_capacity(elections.len());
    for &election in elections {
        let from = election.effective_from()?;
        if from <= day {
            started.push((from, election));
        }
    }
    let Some(latest) = started.iter().map(|(from, _)| *from).max() else { return Ok(None) };
    started.retain(|(from, _)| *from == latest);
    started.sort_by_key(|(_, e)| (e.method() as u8, matches!(e, Election::Initial { .. })));
    let Some(&(_, first)) = started.first() else { return Ok(None) };
    match started.iter().map(|(_, e)| e.method()).find(|m| *m != first.method()) {
        None => Ok(Some((latest, first))),
        Some(other) => {
            Err(Error::ConflictingElections { effective_from: latest, methods: [first.method(), other] })
        }
    }
}

/// The method that applies to a TR on `day` (BilAReM 3.2.1, 3.2.3.1, 3.3).
///
/// **Rule**, in order:
/// 1. Before 01.07.2026: refused (BK6-20-059 applies).
/// 2. Fluctuating without quarter-hour metering: flat-rate in the forecast model; refused in
///    the planned-value model. Metering since `m` keeps flat-rate until
///    [`flat_rate_switch_end`]`(m)`.
/// 3. An election in force (the one with the latest effective day ≤ `day`) decides, if the
///    text admits it; else refused with the reason. Elections of different methods for
///    that effective day are refused: the text ranks none above the other.
/// 4. No election: non-fluctuating TRs exact in the planned-value model, flat-rate in the
///    forecast model (exact on request); fluctuating TRs stay flat-rate if grandfathered
///    (until 31.12.2028), else simplified; refused if the simplified method is closed too.
///
/// ```
/// use bilarem::balancing::BalancingModel;
/// use bilarem::method::{self, Facts, Metering, Method};
/// use bilarem::PlantKind;
/// use jiff::civil::date;
///
/// let facts = Facts {
///     kind: PlantKind::WindOnshore,
///     model: BalancingModel::Forecast,
///     metering: Metering::Since(date(2020, 1, 1)),
///     flat_rate_at_publication: false,
///     weather_measured_at_tr: false,
///     wind_bin_factors_agreed: false,
///     exact_on_request: false,
/// };
/// assert_eq!(method::applicable(&facts, &[], date(2027, 3, 1))?.method, Method::Simplified);
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::BeforeBilarem`], [`Error::MethodNotAdmissible`], [`Error::NoMethod`],
/// [`Error::ConflictingElections`], [`Error::NotFirstOfMonth`], [`Error::TimeOutOfRange`].
pub fn applicable(facts: &Facts, elections: &[Election], day: Date) -> Result<Applicable> {
    if day < RuleSet::BilAReM2026.applies_from() {
        return Err(Error::BeforeBilarem { date: day });
    }
    if facts.kind.is_fluctuating() {
        let metered = match facts.metering {
            Metering::None => None,
            Metering::Since(since) => Some(flat_rate_switch_end(since)?),
        };
        let pending = match metered {
            None => Some(Reason::NoQuarterHourMetering),
            Some(end) if day <= end => Some(Reason::MeteringSwitchPending(end)),
            Some(_) => None,
        };
        if let Some(reason) = pending {
            return if facts.model == BalancingModel::Forecast {
                Ok(Applicable { method: Method::FlatRate, reason })
            } else {
                Err(Error::NoMethod {
                    date: day,
                    reason: "a fluctuating TR in the planned-value model needs quarter-hour metering (3.2.1)",
                })
            };
        }
    }

    if let Some((from, election)) = in_force(elections, day)? {
        let method = election.method();
        return match admissible(facts, method, Some(election), day) {
            Ok(()) => Ok(Applicable { method, reason: Reason::Elected(from) }),
            Err(reason) => Err(Error::MethodNotAdmissible {
                method,
                date: day,
                reason,
                alternative: applicable(facts, &[], day).ok().map(|a| a.method),
            }),
        };
    }

    if !facts.kind.is_fluctuating() {
        return Ok(match facts.model {
            BalancingModel::PlannedValue => {
                Applicable { method: Method::Exact, reason: Reason::PlannedValueModel }
            }
            BalancingModel::Forecast if facts.exact_on_request => {
                Applicable { method: Method::Exact, reason: Reason::ExactOnRequest }
            }
            BalancingModel::Forecast => {
                Applicable { method: Method::FlatRate, reason: Reason::ForecastModel }
            }
        });
    }
    if admissible(facts, Method::FlatRate, None, day).is_ok() {
        return Ok(Applicable { method: Method::FlatRate, reason: Reason::FlatRateGrandfathered });
    }
    match admissible(facts, Method::Simplified, None, day) {
        Ok(()) => Ok(Applicable { method: Method::Simplified, reason: Reason::Default }),
        Err(reason) => Err(Error::NoMethod { date: day, reason }),
    }
}

/// [`applicable`], refusing a `requested` method that is not the one that applies.
///
/// A method the text closes to this TR is refused with the text's reason and the method
/// that applies instead; an admissible method that is not elected (or whose election is
/// not yet in force) is a mismatch naming both, and when its election takes effect.
///
/// # Errors
///
/// [`Error::MethodNotAdmissible`], [`Error::MethodMismatch`], and every error of
/// [`applicable`].
pub fn check(facts: &Facts, elections: &[Election], requested: Method, day: Date) -> Result<Applicable> {
    let a = applicable(facts, elections, day)?;
    if a.method == requested {
        return Ok(a);
    }
    if let Err(reason) = admissible(facts, requested, None, day) {
        return Err(Error::MethodNotAdmissible {
            method: requested,
            date: day,
            reason,
            alternative: Some(a.method),
        });
    }
    let elected_from = elections
        .iter()
        .filter(|e| e.method() == requested)
        .filter_map(|e| e.effective_from().ok())
        .filter(|from| *from > day)
        .min();
    Err(Error::MethodMismatch { requested, applicable: a.method, date: day, elected_from })
}
