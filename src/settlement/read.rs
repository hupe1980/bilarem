//! Reading the data contract's CSV: the rows of a settlement, and the other party's lost
//! energy. No I/O, no dependency.

use core::fmt;

use rust_decimal::Decimal;

use super::{Reported, Row};
use crate::error::{Error, Result};
use crate::limit::Limit;
use crate::time::{QuarterHour, Restriction, parse_instant};

/// The reader stops after this many problems.
const MAX_PROBLEMS: usize = 100;

/// One problem in a CSV text. It names the place, never repeats the text found there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CsvProblem {
    /// The line, from 1.
    pub line: usize,
    /// The field, from 1; 0 for the line as a whole.
    pub field: usize,
    /// The column's name in the contract, where known.
    pub column: Option<&'static str>,
    /// What is wrong.
    pub problem: &'static str,
}

impl fmt::Display for CsvProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}", self.line)?;
        if self.field > 0 {
            write!(f, ", field {}", self.field)?;
        }
        if let Some(column) = self.column {
            write!(f, " ({column})")?;
        }
        write!(f, ": {}", self.problem)
    }
}

/// Read the rows of a settlement from CSV: a header line naming the columns, then one
/// line per quarter hour.
///
/// | Column | Value |
/// |---|---|
/// | `quarter` | required: RFC 3339 with offset, or Berlin local time (`2026-07-14 10:00`, `14.07.2026 10:00`) |
/// | `actual_kw`, `theoretical_kw`, `irradiance_kw_m2`, `planned_kw`, `wind_bin_factor` | numbers |
/// | `partly_measured` | `true` if the actual value is a substitute or partial; empty is `false` |
/// | `restriction` | `redispatch`, `market_adjustment`, `unavailability`, `other` |
/// | `limit` | `request` (reads `actual_kw` and `instructed_kw`), `toleration` (`actual_kw`), `reference_profile` (`instructed_kw`) |
/// | `instructed_kw` | the instruction's `P_max` or `P_min` |
/// | `market_kw` with `market_reported_at` | `P_mbA` and when it was reported |
/// | `available_kw` | `P_bean`; it counts whenever it was reported, so it has no time |
///
/// Every column but `quarter` is optional and an empty field is no value. The separator
/// is `;` if the header has one, else `,`; in a `;` file numbers take a decimal comma,
/// which is what German Excel saves. A thousands separator is refused rather than
/// guessed. Names and keywords are case-insensitive.
///
/// ```
/// use bilarem::settlement::rows_from_csv;
/// use rust_decimal_macros::dec;
///
/// let rows = rows_from_csv(
///     "quarter;actual_kw;limit;instructed_kw\n\
///      14.07.2026 09:45;500;;\n\
///      14.07.2026 10:00;180,5;request;300\n",
/// )?;
/// assert_eq!(rows[1].actual_kw, Some(dec!(180.5)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::Csv`] with every problem (at most 100): an unknown or repeated column, a
/// missing `quarter`, a value that does not read, a limit without the value it reads, a
/// reported value without its time. Whether the rows suffice for a measure is
/// [`settle`](super::settle)'s check.
#[doc(alias = "Zeitreihe")]
pub fn rows_from_csv(text: &str) -> Result<Vec<Row>> {
    let mut problems = Problems::default();
    let Some((header_line, header, rest)) = split(text) else { return Ok(Vec::new()) };
    let sep = separator(header);
    let mut columns: Vec<Col> = Vec::new();
    for (i, name) in fields(header, sep).enumerate() {
        let field = i.saturating_add(1);
        match Col::ALL.iter().find(|c| c.name().eq_ignore_ascii_case(name)) {
            Some(&c) if columns.contains(&c) => {
                problems.push(header_line, field, Some(c.name()), "column given twice")
            }
            Some(&c) => columns.push(c),
            None if name.eq_ignore_ascii_case("available_reported_at") => {
                problems.push(
                    header_line,
                    field,
                    Some("available_reported_at"),
                    "an unavailability counts whenever it was reported (BK8-26-001-A 2.5): drop the column",
                );
                columns.push(Col::Unknown);
            }
            None => {
                problems.push(
                    header_line,
                    field,
                    None,
                    "unknown column; the columns are named as the row fields",
                );
                columns.push(Col::Unknown);
            }
        }
    }
    if !columns.contains(&Col::Quarter) {
        problems.push(header_line, 0, Some("quarter"), "no quarter column");
    }
    if !problems.0.is_empty() {
        return Err(problems.into_error());
    }

    let mut rows = Vec::new();
    for (line, text) in rest {
        if problems.full() {
            break;
        }
        if let Some(row) = read_row(line, text, sep, &columns, &mut problems) {
            rows.push(row);
        }
    }
    if problems.0.is_empty() { Ok(rows) } else { Err(problems.into_error()) }
}

/// Read the other party's lost energy per quarter hour from CSV, for
/// [`compare`](super::compare).
///
/// The quarter hour is the column `quarter_hour`, `quarter` or `Viertelstunde`, the lost
/// energy `lost_energy_kwh`, `kwh` or `Ausfallarbeit kWh`; other columns are ignored, so
/// [`Settlement::to_csv`](super::Settlement::to_csv) in either dialect reads back.
/// Times, separators and numbers as in [`rows_from_csv`].
///
/// ```
/// use bilarem::settlement::lost_energy_from_csv;
/// use rust_decimal_macros::dec;
///
/// let theirs = lost_energy_from_csv("Viertelstunde;Ausfallarbeit kWh\r\n14.07.2026 10:00;300,000\r\n")?;
/// assert_eq!(theirs, [("2026-07-14T10:00+02:00".parse()?, dec!(300))]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::Csv`] with every problem (at most 100).
pub fn lost_energy_from_csv(text: &str) -> Result<Vec<(QuarterHour, Decimal)>> {
    const QUARTER: [&str; 3] = ["quarter_hour", "quarter", "Viertelstunde"];
    const KWH: [&str; 3] = ["lost_energy_kwh", "kwh", "Ausfallarbeit kWh"];
    let mut problems = Problems::default();
    let Some((header_line, header, rest)) = split(text) else { return Ok(Vec::new()) };
    let sep = separator(header);
    let (mut quarter, mut kwh) = (None, None);
    for (i, name) in fields(header, sep).enumerate() {
        let field = i.saturating_add(1);
        for (names, slot, column) in
            [(&QUARTER, &mut quarter, "quarter_hour"), (&KWH, &mut kwh, "lost_energy_kwh")]
        {
            if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                if slot.is_some() {
                    problems.push(header_line, field, Some(column), "column given twice");
                }
                *slot = Some(i);
            }
        }
    }
    let (Some(quarter), Some(kwh)) = (quarter, kwh) else {
        if quarter.is_none() {
            problems.push(header_line, 0, Some("quarter_hour"), "no quarter-hour column");
        }
        if kwh.is_none() {
            problems.push(header_line, 0, Some("lost_energy_kwh"), "no lost-energy column");
        }
        return Err(problems.into_error());
    };
    if !problems.0.is_empty() {
        return Err(problems.into_error());
    }

    let mut values = Vec::new();
    for (line, text) in rest {
        if problems.full() {
            break;
        }
        let cells: Vec<&str> = fields(text, sep).collect();
        let cell = |i: usize| cells.get(i).copied().unwrap_or("");
        let q = read_quarter(cell(quarter))
            .map_err(|p| problems.push(line, quarter.saturating_add(1), Some("quarter_hour"), p))
            .ok();
        let v = match number(cell(kwh), sep) {
            Ok(Some(v)) => Some(v),
            Ok(None) => {
                problems.push(line, kwh.saturating_add(1), Some("lost_energy_kwh"), "empty");
                None
            }
            Err(p) => {
                problems.push(line, kwh.saturating_add(1), Some("lost_energy_kwh"), p);
                None
            }
        };
        if let (Some(q), Some(v)) = (q, v) {
            values.push((q, v));
        }
    }
    if problems.0.is_empty() { Ok(values) } else { Err(problems.into_error()) }
}

#[derive(Default)]
struct Problems(Vec<CsvProblem>);

impl Problems {
    fn push(&mut self, line: usize, field: usize, column: Option<&'static str>, problem: &'static str) {
        if !self.full() {
            self.0.push(CsvProblem { line, field, column, problem });
        }
    }

    fn full(&self) -> bool {
        self.0.len() >= MAX_PROBLEMS
    }

    fn into_error(self) -> Error {
        Error::Csv { problems: self.0 }
    }
}

/// The header (line number, text) and the following non-blank lines; `None` if the text
/// has no header.
#[allow(clippy::type_complexity, reason = "one private helper")]
fn split(text: &str) -> Option<(usize, &str, impl Iterator<Item = (usize, &str)>)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i.saturating_add(1), l.trim_end_matches('\r')))
        .filter(|(_, l)| !l.trim().is_empty());
    let (n, header) = lines.next()?;
    Some((n, header, lines))
}

fn separator(header: &str) -> char {
    if header.contains(';') { ';' } else { ',' }
}

/// The fields of a line, trimmed, with surrounding double quotes removed.
fn fields(line: &str, sep: char) -> impl Iterator<Item = &str> {
    line.split(sep).map(|f| {
        let f = f.trim();
        f.strip_prefix('"').and_then(|g| g.strip_suffix('"')).unwrap_or(f).trim()
    })
}

/// A decimal number; `None` if empty. Only digits, one decimal mark and a leading sign:
/// no exponent, no thousands separator, no digit grouping.
fn number(text: &str, sep: char) -> core::result::Result<Option<Decimal>, &'static str> {
    if text.is_empty() {
        return Ok(None);
    }
    // A comma cannot reach here in a comma file: it separates the fields.
    let mark = if sep == ';' { ',' } else { '.' };
    if sep == ';' && text.contains('.') {
        return Err("a point in a semicolon file: write the decimal comma and no thousands separator");
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    let well_formed = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == mark)
        && digits.chars().filter(|&c| c == mark).count() <= 1
        && digits.chars().any(|c| c.is_ascii_digit());
    if !well_formed {
        return Err("not a number");
    }
    let normal = text.replace(mark, ".");
    Decimal::from_str_exact(&normal).map(Some).map_err(|_| "not a number within 28 digits")
}

fn read_quarter(text: &str) -> core::result::Result<QuarterHour, &'static str> {
    if text.is_empty() {
        return Err("empty");
    }
    QuarterHour::new(parse_instant(text).map_err(time_problem)?).map_err(time_problem)
}

fn read_instant(text: &str) -> core::result::Result<Option<jiff::Timestamp>, &'static str> {
    if text.is_empty() {
        return Ok(None);
    }
    parse_instant(text).map(Some).map_err(time_problem)
}

fn time_problem(e: Error) -> &'static str {
    match e {
        Error::LocalTime { repeated: true, .. } => {
            "a Berlin time that occurs twice: write the offset (+02:00 or +01:00)"
        }
        Error::LocalTime { repeated: false, .. } => "a Berlin time that does not exist",
        Error::MisalignedQuarterHour { .. } => "not the start of a quarter hour",
        Error::TimeOutOfRange => "out of range",
        _ => "not a time: write 2026-07-14T10:00+02:00, 2026-07-14 10:00 or 14.07.2026 10:00",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Col {
    Quarter,
    ActualKw,
    PartlyMeasured,
    Restriction,
    TheoreticalKw,
    IrradianceKwM2,
    PlannedKw,
    Limit,
    InstructedKw,
    MarketKw,
    MarketReportedAt,
    AvailableKw,
    WindBinFactor,
    Unknown,
}

impl Col {
    const ALL: [Self; 13] = [
        Self::Quarter,
        Self::ActualKw,
        Self::PartlyMeasured,
        Self::Restriction,
        Self::TheoreticalKw,
        Self::IrradianceKwM2,
        Self::PlannedKw,
        Self::Limit,
        Self::InstructedKw,
        Self::MarketKw,
        Self::MarketReportedAt,
        Self::AvailableKw,
        Self::WindBinFactor,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Quarter => "quarter",
            Self::ActualKw => "actual_kw",
            Self::PartlyMeasured => "partly_measured",
            Self::Restriction => "restriction",
            Self::TheoreticalKw => "theoretical_kw",
            Self::IrradianceKwM2 => "irradiance_kw_m2",
            Self::PlannedKw => "planned_kw",
            Self::Limit => "limit",
            Self::InstructedKw => "instructed_kw",
            Self::MarketKw => "market_kw",
            Self::MarketReportedAt => "market_reported_at",
            Self::AvailableKw => "available_kw",
            Self::WindBinFactor => "wind_bin_factor",
            Self::Unknown => "",
        }
    }
}

/// A reported value and its time, each with its field.
type Pair = (Option<(usize, Decimal)>, Option<(usize, jiff::Timestamp)>);

/// The values of one line before they become a row.
#[derive(Default)]
struct Cells {
    quarter: Option<QuarterHour>,
    actual: Option<Decimal>,
    partly: bool,
    restriction: Option<Restriction>,
    theoretical: Option<Decimal>,
    irradiance: Option<Decimal>,
    planned: Option<Decimal>,
    limit: Option<(usize, &'static str)>,
    instructed: Option<(usize, Decimal)>,
    market: Pair,
    available: Option<Decimal>,
    wind_bin: Option<Decimal>,
}

fn read_row(line: usize, text: &str, sep: char, columns: &[Col], problems: &mut Problems) -> Option<Row> {
    let before = problems.0.len();
    let mut c = Cells::default();
    for (i, value) in fields(text, sep).enumerate() {
        let field = i.saturating_add(1);
        let Some(&col) = columns.get(i) else {
            if !value.is_empty() {
                problems.push(line, field, None, "more fields than the header names");
            }
            continue;
        };
        let mut num = |slot: &mut Option<Decimal>| match number(value, sep) {
            Ok(v) => *slot = v,
            Err(p) => problems.push(line, field, Some(col.name()), p),
        };
        match col {
            Col::Quarter => match read_quarter(value) {
                Ok(q) => c.quarter = Some(q),
                Err(p) => problems.push(line, field, Some(col.name()), p),
            },
            Col::ActualKw => num(&mut c.actual),
            Col::TheoreticalKw => num(&mut c.theoretical),
            Col::IrradianceKwM2 => num(&mut c.irradiance),
            Col::PlannedKw => num(&mut c.planned),
            Col::WindBinFactor => num(&mut c.wind_bin),
            Col::AvailableKw => num(&mut c.available),
            Col::InstructedKw | Col::MarketKw => {
                let mut v = None;
                num(&mut v);
                let v = v.map(|v| (field, v));
                match col {
                    Col::InstructedKw => c.instructed = v,
                    _ => c.market.0 = v,
                }
            }
            Col::MarketReportedAt => match read_instant(value) {
                Ok(t) => c.market.1 = t.map(|t| (field, t)),
                Err(p) => problems.push(line, field, Some(col.name()), p),
            },
            Col::PartlyMeasured => match value.to_ascii_lowercase().as_str() {
                "" | "false" | "0" | "falsch" => c.partly = false,
                "true" | "1" | "wahr" => c.partly = true,
                _ => problems.push(line, field, Some(col.name()), "not true or false"),
            },
            Col::Restriction => match value.to_ascii_lowercase().as_str() {
                "" => {}
                "redispatch" => c.restriction = Some(Restriction::Redispatch),
                "market_adjustment" => c.restriction = Some(Restriction::MarketAdjustment),
                "unavailability" => c.restriction = Some(Restriction::Unavailability),
                "other" => c.restriction = Some(Restriction::Other),
                _ => problems.push(
                    line,
                    field,
                    Some(col.name()),
                    "not redispatch, market_adjustment, unavailability or other",
                ),
            },
            Col::Limit => match value.to_ascii_lowercase().as_str() {
                "" => {}
                v @ ("request" | "toleration" | "reference_profile") => {
                    c.limit = Some((field, limit_name(v)))
                }
                _ => problems.push(
                    line,
                    field,
                    Some(col.name()),
                    "not request, toleration or reference_profile",
                ),
            },
            Col::Unknown => {}
        }
    }
    if c.quarter.is_none() && problems.0.len() == before {
        problems.push(line, 0, Some("quarter"), "empty");
    }
    // A value that did not read is not reported again as missing.
    let unread =
        |column: &str| problems.0.get(before..).is_some_and(|p| p.iter().any(|p| p.column == Some(column)));
    if unread("actual_kw") {
        c.actual.get_or_insert(Decimal::ZERO);
    }
    if unread("instructed_kw") && c.limit.is_some() {
        c.instructed.get_or_insert((0, Decimal::ZERO));
    }
    let limit = build_limit(line, &c, problems);
    let market = reported(line, c.market, "market_kw", "market_reported_at", problems);
    if let Some(found) = problems.0.get_mut(before..) {
        found.sort_by_key(|p| p.field);
    }
    if problems.0.len() != before {
        return None;
    }
    let mut row = Row::new(c.quarter?);
    row.actual_kw = c.actual;
    row.partly_measured = c.partly;
    row.restriction = c.restriction;
    row.theoretical_kw = c.theoretical;
    row.irradiance_kw_m2 = c.irradiance;
    row.planned_kw = c.planned;
    row.limit = limit;
    row.market = market;
    row.available_kw = c.available;
    row.wind_bin_factor = c.wind_bin;
    Some(row)
}

fn limit_name(value: &str) -> &'static str {
    match value {
        "request" => "request",
        "toleration" => "toleration",
        _ => "reference_profile",
    }
}

fn build_limit(line: usize, c: &Cells, problems: &mut Problems) -> Option<Limit> {
    let instructed = c.instructed.map(|(_, v)| v);
    let Some((field, kind)) = c.limit else {
        if let Some((field, _)) = c.instructed {
            problems.push(line, field, Some("instructed_kw"), "no limit reads it: set limit");
        }
        return None;
    };
    let mut need = |problem| {
        problems.push(line, field, Some("limit"), problem);
        None
    };
    match (kind, c.actual, instructed) {
        ("request", Some(actual_kw), Some(instructed_kw)) => {
            Some(Limit::Request { actual_kw, instructed_kw })
        }
        ("request", _, _) => need("request needs actual_kw and instructed_kw"),
        ("toleration", Some(actual_kw), None) => Some(Limit::Toleration { actual_kw }),
        ("toleration", None, _) => need("toleration needs actual_kw"),
        ("toleration", Some(_), Some(_)) => need("toleration reads no instructed_kw"),
        (_, _, Some(instructed_kw)) => Some(Limit::ReferenceProfile { instructed_kw }),
        (_, _, None) => need("reference_profile needs instructed_kw"),
    }
}

fn reported(
    line: usize,
    pair: Pair,
    kw: &'static str,
    at: &'static str,
    problems: &mut Problems,
) -> Option<Reported> {
    match pair {
        (Some((_, kw)), Some((_, reported_at))) => Some(Reported { kw, reported_at }),
        (Some((field, _)), None) => {
            problems.push(line, field, Some(kw), "needs the time it was reported");
            None
        }
        (None, Some((field, _))) => {
            problems.push(line, field, Some(at), "a report time without a value");
            None
        }
        (None, None) => None,
    }
}
