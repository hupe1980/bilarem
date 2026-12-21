//! One error type for every rule: it carries its data, names the chapter and states the
//! remedy the text offers.

use core::fmt;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use rust_decimal::Decimal;

use crate::method::Method;
use crate::settlement::{CsvProblem, Issue};
use crate::time::QuarterHour;
use crate::wind::bin::Bin;

/// A chapter of BilAReM (BNetzA BK6-23-241, Anlage), e.g. `3.2.2.1`, or of BK8-26-001-A,
/// the decision on the reimbursement in the forecast model.
///
/// Displays as `BilAReM 3.2.2.1` or `BK8-26-001-A 2.2`; serializes as `3.2.2.1` or
/// `BK8-26-001-A 2.2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chapter {
    decision: &'static str,
    section: &'static str,
}

const BILAREM: &str = "BilAReM";

impl Chapter {
    const fn bilarem(section: &'static str) -> Self {
        Self { decision: BILAREM, section }
    }

    /// 1: definitions.
    pub const DEFINITIONS: Self = Self::bilarem("1");
    /// 2.1.3: financial correction in the planned-value model.
    pub const FINANCIAL_CORRECTION: Self = Self::bilarem("2.1.3");
    /// 2.3.2: assignment to the planned-value model.
    pub const ASSIGNMENT: Self = Self::bilarem("2.3.2");
    /// 3: lost energy; split of market-location values onto TRs.
    pub const LOST_ENERGY: Self = Self::bilarem("3");
    /// 3.1: value of the power limitation.
    pub const LIMIT: Self = Self::bilarem("3.1");
    /// 3.2.1: methods for fluctuating plants.
    pub const METHODS: Self = Self::bilarem("3.2.1");
    /// 3.2.2.1: wind onshore, exact method.
    pub const WIND_EXACT: Self = Self::bilarem("3.2.2.1");
    /// 3.2.2.2: wind onshore, simplified method.
    pub const WIND_SIMPLIFIED: Self = Self::bilarem("3.2.2.2");
    /// 3.2.2.3: wind onshore, flat-rate method.
    pub const WIND_FLAT_RATE: Self = Self::bilarem("3.2.2.3");
    /// 3.2.3.1: wind offshore, methods and the Wind-Bin election.
    pub const OFFSHORE: Self = Self::bilarem("3.2.3.1");
    /// 3.2.3.2: Wind-Bin method.
    pub const WIND_BIN: Self = Self::bilarem("3.2.3.2");
    /// 3.2.4.1: solar, exact method.
    pub const SOLAR_EXACT: Self = Self::bilarem("3.2.4.1");
    /// 3.2.4.2: solar, simplified method.
    pub const SOLAR_SIMPLIFIED: Self = Self::bilarem("3.2.4.2");
    /// 3.2.4.3: solar, flat-rate method.
    pub const SOLAR_FLAT_RATE: Self = Self::bilarem("3.2.4.3");
    /// 3.3: non-fluctuating plants, methods.
    pub const NON_FLUCTUATING: Self = Self::bilarem("3.3");
    /// 3.3.1: non-fluctuating plants, exact method.
    pub const DISPATCHABLE_EXACT: Self = Self::bilarem("3.3.1");
    /// 3.3.2: non-fluctuating plants, flat-rate method.
    pub const DISPATCHABLE_FLAT_RATE: Self = Self::bilarem("3.3.2");
    /// 3.4: overbuilt connections.
    pub const OVERBUILD: Self = Self::bilarem("3.4");
    /// 6.3.1: pre-information in the forecast model.
    pub const PRE_INFORMATION: Self = Self::bilarem("6.3.1");
    /// 6.4.3: end of the reconciliation of lost energy.
    pub const RECONCILIATION: Self = Self::bilarem("6.4.3");

    /// BK8-26-001-A 2.2–2.6: reimbursement of the missing balancing in the forecast model.
    pub const REIMBURSEMENT: Self = Self { decision: "BK8-26-001-A", section: "2" };

    /// The section number, e.g. `"3.2.2.1"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.section
    }

    /// The decision: `"BilAReM"` or `"BK8-26-001-A"`.
    #[must_use]
    pub const fn decision(self) -> &'static str {
        self.decision
    }
}

impl fmt::Display for Chapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.decision, self.section)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Chapter {
    fn serialize<S: serde::Serializer>(&self, s: S) -> core::result::Result<S::Ok, S::Error> {
        if self.decision == BILAREM { s.serialize_str(self.section) } else { s.collect_str(self) }
    }
}

/// Why a comparison window or day was not found: what the candidates failed on.
///
/// A candidate is counted once, under the first test it fails, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Rejections {
    /// Candidates looked at.
    pub considered: usize,
    /// Inside the measure itself.
    pub in_measure: usize,
    /// In the month after the measure's month ("Folgemonat").
    pub following_month: usize,
    /// Not fully measured (substitute value, partial interval).
    pub not_fully_measured: usize,
    /// Feed-in restricted (redispatch, market adjustment, unavailability, other).
    pub restricted: usize,
    /// Below 10 % of the rated power.
    pub below_threshold: usize,
}

/// Every way a rule can refuse.
///
/// `Display` names the German term and the chapter, then the remedy the text offers;
/// [`Error::chapter`] and [`Error::remedy`] give both as data so a UI can render its own
/// language.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An instant that is not the start of a quarter hour.
    MisalignedQuarterHour {
        /// The instant passed.
        instant: Timestamp,
    },
    /// An instant or date so close to the end of the calendar that the next quarter hour,
    /// day or month cannot be represented.
    TimeOutOfRange,
    /// A measure whose end is not after its start.
    EmptyMeasure {
        /// Start passed.
        start: Timestamp,
        /// End passed.
        end: Timestamp,
    },
    /// A value that must not be negative.
    Negative {
        /// The field, e.g. `rated_kw`.
        field: &'static str,
        /// The value passed.
        value: Decimal,
    },
    /// A count that must be above zero.
    NotPositive {
        /// The field, e.g. `minutes_per_sample`.
        field: &'static str,
    },
    /// A float that is NaN or infinite, or too large for a decimal.
    NotFinite {
        /// The field.
        field: &'static str,
    },
    /// A result too large for a decimal (above about 7.9 × 10²⁸).
    Overflow {
        /// The rule that overflowed.
        chapter: Chapter,
    },
    /// A divisor that is zero or negative.
    DivisionByZero {
        /// The divisor, e.g. `P_VZ,theo`.
        field: &'static str,
        /// The rule.
        chapter: Chapter,
    },
    /// Two candidates for the same quarter hour.
    DuplicateQuarterHour {
        /// The quarter hour given twice.
        quarter: QuarterHour,
    },
    /// No admissible comparison window (Vergleichszeitraum) for the wind correction factor.
    NoComparisonWindow {
        /// Start of the measure.
        measure_start: QuarterHour,
        /// What the candidates failed on.
        rejections: Rejections,
    },
    /// No admissible comparison day (Vergleichstag) for solar.
    NoComparisonDay {
        /// Start of the measure.
        measure_start: QuarterHour,
        /// What the candidates failed on.
        rejections: Rejections,
    },
    /// No fully measured, unrestricted quarter hour before the measure (`P_0`).
    NoLastUnrestricted {
        /// Start of the measure.
        measure_start: QuarterHour,
    },
    /// A certified power curve that cannot be used.
    InvalidCurve {
        /// What is wrong.
        reason: &'static str,
    },
    /// An average over no values.
    NoSamples,
    /// Two power factors for one wind bin (3.2.3.2).
    DuplicateBin {
        /// The bin given twice.
        bin: Bin,
    },
    /// A power factor below zero (3.2.3.2: `KF_LBin ≥ 0`).
    NegativeBinFactor {
        /// The bin.
        bin: Bin,
        /// The factor passed.
        value: Decimal,
    },
    /// Elections of different methods that take effect on the same day (3.2.1).
    ConflictingElections {
        /// The day both take effect.
        effective_from: Date,
        /// Two of the methods elected, in the order [`Method`] lists them.
        methods: [Method; 2],
    },
    /// A wind bin with fewer than three pairs or less than 30 minutes of valid data
    /// (3.2.3.2).
    BinUnderfilled {
        /// Pairs in the bin.
        samples: usize,
        /// Minutes of valid data.
        minutes: u32,
    },
    /// A loss factor `KF_V` outside `]0;1[`.
    LossFactorOutOfRange {
        /// The factor computed.
        value: Decimal,
    },
    /// A day before BilAReM chapter 3 applies (01.07.2026).
    BeforeBilarem {
        /// The day asked about.
        date: Date,
    },
    /// A day outside BK8-26-001-A, the reimbursement in the forecast model
    /// (01.01.2027–31.12.2031).
    ReimbursementNotInForce {
        /// The day asked about.
        date: Date,
    },
    /// A method the text does not admit for this TR on this day.
    MethodNotAdmissible {
        /// The method.
        method: Method,
        /// The day.
        date: Date,
        /// Why, in the text's terms.
        reason: &'static str,
        /// The method that applies instead, if one does.
        alternative: Option<Method>,
    },
    /// A method requested that is not the one that applies.
    MethodMismatch {
        /// Requested.
        requested: Method,
        /// Applicable on that day.
        applicable: Method,
        /// The day.
        date: Date,
        /// When an election of the requested method takes effect, if one is made but not yet
        /// in force.
        elected_from: Option<Date>,
    },
    /// No method can apply: every admissible one is closed.
    NoMethod {
        /// The day.
        date: Date,
        /// Why.
        reason: &'static str,
    },
    /// An initial assignment (or a date that must be) not on the first of a month.
    NotFirstOfMonth {
        /// The date passed.
        date: Date,
    },
    /// An assignment to the planned-value model on a day other than 01.01., 01.04.,
    /// 01.07. or 01.10.
    NotEffectiveDate {
        /// The date passed.
        date: Date,
        /// The next effective date.
        next: Date,
    },
    /// An assignment notice given less than six months before it takes effect.
    NoticeTooShort {
        /// The effective date asked for.
        effective_on: Date,
        /// The earliest admissible effective date for this notice.
        earliest: Date,
    },
    /// A return from the planned-value to the forecast model.
    NoReturnToForecast,
    /// A working-day calendar with no working day within a year of a date.
    NoWorkingDay {
        /// Where the search started.
        from: Date,
    },
    /// A split with no weights, or weights summing to zero or less.
    NoWeights,
    /// Substitute weather values formed before the operator's deadline passed.
    SubstituteBeforeDeadline {
        /// The deadline.
        due: Date,
    },
    /// Weather data delivered after the deadline.
    WeatherDataLate {
        /// When it arrived.
        delivered_on: Date,
        /// The deadline.
        due: Date,
    },
    /// The rows of a settlement are incomplete or ambiguous: every problem, sorted by
    /// quarter hour.
    Rows {
        /// The problems.
        issues: Vec<Issue>,
    },
    /// Text that is neither RFC 3339 with an offset nor a Berlin local time.
    NotATime,
    /// A Berlin local time that occurs twice (the hour repeated at the end of summer
    /// time) or not at all (the hour skipped at its start).
    LocalTime {
        /// The local time.
        local: DateTime,
        /// `true` if it occurs twice, `false` if not at all.
        repeated: bool,
    },
    /// CSV text that cannot be read: every problem, in order, at most 100.
    Csv {
        /// The problems.
        problems: Vec<CsvProblem>,
    },
    /// Settlements that cannot be capped together at one grid location (3.4).
    NotOneLocation {
        /// The settlement at fault, by position (0 for an empty list).
        index: usize,
        /// Why.
        reason: &'static str,
    },
}

impl Error {
    /// The chapter of BilAReM the refusal rests on, if any.
    #[must_use]
    pub fn chapter(&self) -> Option<Chapter> {
        Some(match self {
            Self::Overflow { chapter } | Self::DivisionByZero { chapter, .. } => *chapter,
            Self::NoComparisonWindow { .. } => Chapter::WIND_EXACT,
            Self::NoComparisonDay { .. } => Chapter::SOLAR_EXACT,
            Self::NoLastUnrestricted { .. } => Chapter::WIND_FLAT_RATE,
            Self::InvalidCurve { .. } => Chapter::WIND_EXACT,
            Self::LossFactorOutOfRange { .. }
            | Self::BinUnderfilled { .. }
            | Self::DuplicateBin { .. }
            | Self::NegativeBinFactor { .. } => Chapter::WIND_BIN,
            Self::BeforeBilarem { .. }
            | Self::MethodNotAdmissible { .. }
            | Self::MethodMismatch { .. }
            | Self::NoMethod { .. }
            | Self::ConflictingElections { .. }
            | Self::NotFirstOfMonth { .. } => Chapter::METHODS,
            Self::NotEffectiveDate { .. } | Self::NoticeTooShort { .. } | Self::NoReturnToForecast => {
                Chapter::ASSIGNMENT
            }
            Self::SubstituteBeforeDeadline { .. } | Self::WeatherDataLate { .. } => Chapter::METHODS,
            Self::NoWeights => Chapter::LOST_ENERGY,
            Self::ReimbursementNotInForce { .. } => Chapter::REIMBURSEMENT,
            Self::NotOneLocation { .. } => Chapter::OVERBUILD,
            Self::MisalignedQuarterHour { .. }
            | Self::TimeOutOfRange
            | Self::EmptyMeasure { .. }
            | Self::Negative { .. }
            | Self::NotPositive { .. }
            | Self::NotFinite { .. }
            | Self::DuplicateQuarterHour { .. }
            | Self::NoSamples
            | Self::NoWorkingDay { .. }
            | Self::NotATime
            | Self::LocalTime { .. }
            | Self::Csv { .. }
            | Self::Rows { .. } => return None,
        })
    }

    /// What the text offers instead, or what to fix; `None` only where the text offers
    /// nothing and the input is not at fault (Display then says so).
    #[must_use]
    pub fn remedy(&self) -> Option<&'static str> {
        Some(match self {
            Self::MisalignedQuarterHour { .. } => {
                "pass the start of the quarter hour: :00, :15, :30 or :45, whole seconds"
            }
            Self::TimeOutOfRange => "pass an instant between the years 0001 and 9998",
            Self::EmptyMeasure { .. } => "the end is exclusive and must be a later quarter-hour start",
            Self::Negative { .. } => {
                "pass a value of zero or more, and check the sign convention of its source"
            }
            Self::NotPositive { .. } => "pass a number above zero",
            Self::DuplicateBin { .. } => "pass one factor per bin: the list may have been merged twice",
            Self::NegativeBinFactor { .. } => "KF_LBin is at least 0: set a negative mean power to 0",
            Self::ConflictingElections { .. } => {
                "pass only the election that counts: the text does not rank two declarations for one day"
            }
            Self::NotFinite { .. } => "pass a finite number",
            Self::Overflow { .. } => "check the units (kW, kWh, kW/m²): no quarter-hour mean is this large",
            Self::DivisionByZero { .. } => {
                "a comparison mean of zero cannot set a factor: select another comparison window or day"
            }
            Self::DuplicateQuarterHour { .. } => "pass each quarter hour once",
            Self::NoComparisonWindow { .. } => {
                "the text allows the theoretical values of a neighbouring TR for the four quarter \
                 hours before or after the measure as substitute (3.2.2.1, last paragraph)"
            }
            Self::NoComparisonDay { .. } => return None,
            Self::NoLastUnrestricted { .. } => {
                "without quarter-hour metering, P_0 is the value balanced under the \
                 reference-profile method (3.2.2.3)"
            }
            Self::InvalidCurve { .. } => {
                "pass the certified curve (Anlage 2 Nr. 5 EEG 2023) as published, or the FGW TR 6 \
                 Anhang C substitute curve while none is certified"
            }
            Self::NoSamples => "pass at least one value",
            Self::BinUnderfilled { .. } => {
                "use the substitute in the text's order: previous month, following month, the \
                 twelve-month mean, else 1 (bin::Sources::resolve)"
            }
            Self::LossFactorOutOfRange { .. } => {
                "E_Einsp must be below ΣE_WEA, both over twelve months of complete SCADA pairs"
            }
            Self::BeforeBilarem { .. } => "measures before 01.07.2026 are settled under BK6-20-059",
            Self::ReimbursementNotInForce { .. } => {
                "before 01.01.2027 BK6 and BK8 Mitteilung Nr. 12 applies; from 01.01.2032 the grid \
                 operator balances (§ 14 Abs. 1 S. 3 EnWG)"
            }
            Self::MethodNotAdmissible { .. } => {
                "settle with the method that applies, or elect an admissible one"
            }
            Self::NoMethod { .. } => {
                "elect an admissible method: exact is admissible for every fluctuating TR with \
                 quarter-hour metering"
            }
            Self::MethodMismatch { .. } => "settle with the applicable method",
            Self::NotFirstOfMonth { .. } => "an initial assignment takes effect at the start of a month",
            Self::NotEffectiveDate { .. } => "use the next quarter start",
            Self::NoticeTooShort { .. } => "use the earliest admissible effective date",
            Self::NoReturnToForecast => "an SR in the planned-value model stays there",
            Self::NoWorkingDay { .. } => "use a calendar with working days, e.g. calendar::MaKo",
            Self::NoWeights => "pass weights that sum to more than zero",
            Self::Rows { .. } => {
                "supply the rows and values listed; outside the measure a missing value only removes a candidate"
            }
            Self::NotATime => {
                "write RFC 3339 with the offset (2026-07-14T10:00+02:00) or Berlin local time \
                 (2026-07-14 10:00 or 14.07.2026 10:00)"
            }
            Self::LocalTime { .. } => {
                "write the instant with its offset: +02:00 in summer time, +01:00 in winter time"
            }
            Self::Csv { .. } => {
                "fix the fields listed: the header names the columns; numbers have a decimal point, \
                 or a decimal comma in a semicolon file, and no thousands separator"
            }
            Self::NotOneLocation { .. } => {
                "pass the uncapped settlements of one measure for every TR behind the grid location"
            }
            Self::SubstituteBeforeDeadline { .. } => {
                "the grid operator may form substitute values only after the deadline"
            }
            Self::WeatherDataLate { .. } => {
                "the grid operator forms substitute values from reference plants or weather data (3.2.1)"
            }
        })
    }

    fn message(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MisalignedQuarterHour { instant } => {
                write!(f, "{instant} is not the start of a quarter hour (Viertelstunde)")
            }
            Self::TimeOutOfRange => f.write_str("instant or date out of the representable range"),
            Self::EmptyMeasure { start, end } => {
                write!(f, "measure from {start} to {end} is empty (Redispatch-Maßnahme)")
            }
            Self::Negative { field, value } => write!(f, "{field} is negative: {value}"),
            Self::NotPositive { field } => write!(f, "{field} is zero"),
            Self::DuplicateBin { bin } => write!(f, "{bin} has more than one power factor (Leistungsfaktor)"),
            Self::NegativeBinFactor { bin, value } => {
                write!(f, "{bin} has a negative power factor (Leistungsfaktor): {value}")
            }
            Self::ConflictingElections { effective_from, methods: [a, b] } => {
                write!(f, "both {a} and {b} are elected (Festlegung) from {effective_from}")
            }
            Self::NotFinite { field } => write!(f, "{field} is not a finite number"),
            Self::Overflow { .. } => f.write_str("arithmetic overflow"),
            Self::DivisionByZero { field, .. } => write!(f, "divisor {field} is zero or negative"),
            Self::DuplicateQuarterHour { quarter } => {
                write!(f, "quarter hour {quarter} is given twice")
            }
            Self::NoComparisonWindow { measure_start, rejections: r } => write!(
                f,
                "no comparison window (Vergleichszeitraum) for the measure starting {measure_start}: \
                 of {} candidates, {} in the measure, {} in the following month, {} not fully \
                 measured, {} restricted, {} below 10 % of rated power",
                r.considered,
                r.in_measure,
                r.following_month,
                r.not_fully_measured,
                r.restricted,
                r.below_threshold
            ),
            Self::NoComparisonDay { measure_start, rejections: r } => write!(
                f,
                "no comparison day (Vergleichstag) for the measure starting {measure_start}: of {} \
                 candidates, {} on measure days, {} in the following month, {} restricted, {} \
                 below 10 % of rated power; the text names no substitute",
                r.considered, r.in_measure, r.following_month, r.restricted, r.below_threshold
            ),
            Self::NoLastUnrestricted { measure_start } => {
                write!(f, "no fully measured, unrestricted quarter hour before {measure_start} (P_0)")
            }
            Self::InvalidCurve { reason } => {
                write!(f, "certified power curve (Leistungskennlinie) unusable: {reason}")
            }
            Self::NoSamples => f.write_str("no values to average"),
            Self::BinUnderfilled { samples, minutes } => write!(
                f,
                "wind bin underfilled: {samples} pairs, {minutes} minutes (at least 3 pairs and 30 minutes)"
            ),
            Self::LossFactorOutOfRange { value } => {
                write!(f, "loss factor (Verlustfaktor) KF_V = {value} is not in ]0;1[")
            }
            Self::BeforeBilarem { date } => {
                write!(f, "{date} is before BilAReM chapter 3 applies (01.07.2026)")
            }
            Self::ReimbursementNotInForce { date } => write!(
                f,
                "{date} is outside the reimbursement (Aufwendungsersatz) of 01.01.2027 to 31.12.2031"
            ),
            Self::MethodNotAdmissible { method, date, reason, alternative } => {
                write!(f, "{method} is not admissible on {date}: {reason}")?;
                match alternative {
                    Some(a) => write!(f, "; {a} applies instead"),
                    None => Ok(()),
                }
            }
            Self::MethodMismatch { requested, applicable, date, elected_from } => {
                write!(f, "{requested} requested, but {applicable} applies on {date}")?;
                match elected_from {
                    Some(from) => write!(f, "; the election of {requested} takes effect on {from}"),
                    None => Ok(()),
                }
            }
            Self::NoMethod { date, reason } => {
                write!(f, "no method (Abrechnungsvariante) applies on {date}: {reason}")
            }
            Self::NotFirstOfMonth { date } => write!(f, "{date} is not the first of a month"),
            Self::NotEffectiveDate { date, next } => write!(
                f,
                "{date} is not an effective date of the planned-value model (Planwertmodell); \
                 the next is {next}"
            ),
            Self::NoticeTooShort { effective_on, earliest } => write!(
                f,
                "assignment notice (Zuordnungsmitteilung) less than six months before {effective_on}; \
                 earliest admissible {earliest}"
            ),
            Self::NoReturnToForecast => f.write_str(
                "an SR in the planned-value model cannot be assigned to the forecast model (Prognosemodell)",
            ),
            Self::NoWorkingDay { from } => {
                write!(f, "no working day (Werktag) within a year of {from}")
            }
            Self::NoWeights => f.write_str("no weights, or weights summing to zero"),
            Self::Rows { issues } => {
                write!(
                    f,
                    "{} problem{} in the rows",
                    issues.len(),
                    if issues.len() == 1 { "" } else { "s" }
                )?;
                for (i, issue) in issues.iter().enumerate() {
                    f.write_str(if i == 0 { ": " } else { "; " })?;
                    write!(f, "{issue}")?;
                }
                Ok(())
            }
            Self::NotATime => f.write_str("not a time"),
            Self::LocalTime { local, repeated: true } => {
                write!(f, "{local} occurs twice in Berlin (end of summer time)")
            }
            Self::LocalTime { local, repeated: false } => {
                write!(f, "{local} does not exist in Berlin (start of summer time)")
            }
            Self::Csv { problems } => {
                write!(
                    f,
                    "{} problem{} in the CSV",
                    problems.len(),
                    if problems.len() == 1 { "" } else { "s" }
                )?;
                for (i, problem) in problems.iter().enumerate() {
                    f.write_str(if i == 0 { ": " } else { "; " })?;
                    write!(f, "{problem}")?;
                }
                Ok(())
            }
            Self::NotOneLocation { index, reason } => {
                write!(
                    f,
                    "settlement {index} cannot be capped at this grid location (Netzlokation): {reason}"
                )
            }
            Self::SubstituteBeforeDeadline { due } => {
                write!(f, "substitute weather values (Ersatzwerte) before the operator's deadline {due}")
            }
            Self::WeatherDataLate { delivered_on, due } => {
                write!(f, "weather data delivered {delivered_on}, after the deadline {due}")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message(f)?;
        if let Some(chapter) = self.chapter() {
            write!(f, " ({chapter})")?;
        }
        match self.remedy() {
            Some(remedy) => write!(f, ". Remedy: {remedy}"),
            None => f.write_str(". The text offers no remedy"),
        }
    }
}

impl std::error::Error for Error {}

/// `Result` with this crate's [`Error`].
pub type Result<T, E = Error> = core::result::Result<T, E>;
