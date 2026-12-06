//! Quarter hours, measures and the two clocks of BilAReM: the Berlin calendar for days and
//! months, UTC+1 all year for the solar plant-factor table.

use core::fmt;
use core::str::FromStr;

use jiff::civil::{Date, DateTime};
use jiff::tz::{self, AmbiguousOffset, TimeZone};
use jiff::{SignedDuration, Timestamp};

use crate::error::{Error, Result};

/// Europe/Berlin, compiled in: no host database, no runtime lookup.
static BERLIN: TimeZone = tz::get!("Europe/Berlin");

const QUARTER_SECONDS: i64 = 900;
const QUARTER: SignedDuration = SignedDuration::from_mins(15);

/// One quarter hour of the settlement grid, identified by its start instant.
///
/// The instant is on a 15-minute UTC boundary (which is also one in Berlin); a quarter
/// hour knows its Berlin day and month and its UTC+1 clock time, so no caller chooses an
/// offset. Parse it from RFC 3339 with any offset: `"2026-09-14T14:00+02:00"` and
/// `"2026-09-14T12:00Z"` are the same quarter hour.
///
/// ```
/// use bilarem::QuarterHour;
///
/// let q: QuarterHour = "2026-09-30T22:30Z".parse()?;
/// assert_eq!(q.berlin_date().to_string(), "2026-10-01"); // 00:30 in Berlin
/// assert_eq!(q.to_string(), "2026-10-01 00:30+02:00");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[doc(alias = "Viertelstunde")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "Timestamp", into = "Timestamp"))]
pub struct QuarterHour(Timestamp);

impl QuarterHour {
    /// The quarter hour starting at `start`.
    ///
    /// # Errors
    ///
    /// [`Error::MisalignedQuarterHour`] off a quarter-hour start (or with sub-seconds);
    /// [`Error::TimeOutOfRange`] if the quarter hour's end cannot be represented.
    pub fn new(start: Timestamp) -> Result<Self> {
        let aligned = start.subsec_nanosecond() == 0
            && start.as_second().checked_rem_euclid(QUARTER_SECONDS) == Some(0);
        if !aligned {
            return Err(Error::MisalignedQuarterHour { instant: start });
        }
        start.checked_add(QUARTER).map_err(|_| Error::TimeOutOfRange)?;
        Ok(Self(start))
    }

    /// The quarter hour containing `instant`.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOutOfRange`] at the ends of the representable range.
    pub fn containing(instant: Timestamp) -> Result<Self> {
        let s = instant.as_second();
        let offset = s.checked_rem_euclid(QUARTER_SECONDS).ok_or(Error::TimeOutOfRange)?;
        let start = s.checked_sub(offset).ok_or(Error::TimeOutOfRange)?;
        Self::new(Timestamp::from_second(start).map_err(|_| Error::TimeOutOfRange)?)
    }

    /// The start instant.
    #[must_use]
    pub const fn start(self) -> Timestamp {
        self.0
    }

    /// The end instant (exclusive), 15 minutes after the start.
    #[must_use]
    pub fn end(self) -> Timestamp {
        // Representable: checked in `new`.
        self.0.checked_add(QUARTER).unwrap_or(self.0)
    }

    /// The next quarter hour, `None` at the end of the representable range.
    #[must_use]
    pub fn next(self) -> Option<Self> {
        Self::new(self.end()).ok()
    }

    /// The previous quarter hour, `None` at the start of the representable range.
    #[must_use]
    pub fn prev(self) -> Option<Self> {
        Self::new(self.0.checked_sub(QUARTER).ok()?).ok()
    }

    /// The settlement day: the Berlin calendar day the quarter hour lies in.
    #[doc(alias = "Liefertag")]
    #[must_use]
    pub fn berlin_date(self) -> Date {
        BERLIN.to_datetime(self.0).date()
    }

    /// The Berlin wall-clock time of the start.
    #[must_use]
    pub fn berlin_datetime(self) -> DateTime {
        BERLIN.to_datetime(self.0)
    }

    /// The start on the UTC+1 clock (MEZ all year), the clock of the solar plant-factor
    /// table (BilAReM 3.2.4.3).
    #[doc(alias = "MEZ")]
    #[must_use]
    pub fn utc_plus_one(self) -> DateTime {
        tz::offset(1).to_datetime(self.0)
    }

    /// Whole quarter hours from `self` to `later` (negative if `later` is earlier).
    pub(crate) fn quarters_until(self, later: Self) -> i64 {
        later.0.as_second().saturating_sub(self.0.as_second()).checked_div(QUARTER_SECONDS).unwrap_or(0)
    }
}

impl TryFrom<Timestamp> for QuarterHour {
    type Error = Error;

    fn try_from(start: Timestamp) -> Result<Self> {
        Self::new(start)
    }
}

impl From<QuarterHour> for Timestamp {
    fn from(q: QuarterHour) -> Self {
        q.0
    }
}

impl FromStr for QuarterHour {
    type Err = Error;

    /// RFC 3339 with an offset (`2026-07-14T10:00+02:00`, `…Z`), or Berlin local time
    /// (`2026-07-14 10:00`, `14.07.2026 10:00`).
    ///
    /// ```
    /// use bilarem::{Error, QuarterHour};
    ///
    /// let q: QuarterHour = "14.07.2026 10:00".parse()?;
    /// assert_eq!(q, "2026-07-14T08:00Z".parse()?);
    /// // 02:30 on 25 October 2026 happens twice in Berlin: write the offset.
    /// assert!(matches!("2026-10-25 02:30".parse::<QuarterHour>(), Err(Error::LocalTime { repeated: true, .. })));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    fn from_str(s: &str) -> Result<Self> {
        Self::new(parse_instant(s)?)
    }
}

/// An instant from RFC 3339 with an offset, or from Berlin local time
/// (`YYYY-MM-DD HH:MM[:SS]`, `DD.MM.YYYY HH:MM[:SS]`).
///
/// # Errors
///
/// [`Error::NotATime`] for anything else; [`Error::LocalTime`] for a local time that
/// occurs twice (end of summer time) or not at all (its start).
pub(crate) fn parse_instant(s: &str) -> Result<Timestamp> {
    let s = s.trim();
    if let Ok(ts) = s.parse::<Timestamp>() {
        return Ok(ts);
    }
    let local = local_datetime(s).ok_or(Error::NotATime)?;
    match BERLIN.to_ambiguous_timestamp(local).offset() {
        AmbiguousOffset::Unambiguous { offset } => {
            offset.to_timestamp(local).map_err(|_| Error::TimeOutOfRange)
        }
        AmbiguousOffset::Fold { .. } => Err(Error::LocalTime { local, repeated: true }),
        AmbiguousOffset::Gap { .. } => Err(Error::LocalTime { local, repeated: false }),
    }
}

/// `YYYY-MM-DD HH:MM[:SS]` (or with `T`) and `DD.MM.YYYY HH:MM[:SS]`, without offset.
fn local_datetime(s: &str) -> Option<DateTime> {
    if let Ok(dt) = s.parse::<DateTime>() {
        return Some(dt);
    }
    ["%d.%m.%Y %H:%M:%S", "%d.%m.%Y %H:%M"].iter().find_map(|f| DateTime::strptime(f, s).ok())
}

impl QuarterHour {
    /// Berlin local time with its offset; `sep` between date and time, `seconds` adds
    /// `:00` (RFC 3339).
    pub(crate) fn write_berlin(self, f: &mut impl fmt::Write, sep: char, seconds: bool) -> fmt::Result {
        write_berlin(self.0, f, sep, seconds)
    }
}

/// Any instant in Berlin local time with its offset; `seconds` writes them (RFC 3339).
pub(crate) fn write_berlin(ts: Timestamp, f: &mut impl fmt::Write, sep: char, seconds: bool) -> fmt::Result {
    let dt = BERLIN.to_datetime(ts);
    let secs = BERLIN.to_offset(ts).seconds();
    let sign = if secs < 0 { '-' } else { '+' };
    let abs = secs.unsigned_abs();
    write!(f, "{}{sep}{:02}:{:02}", dt.date(), dt.hour(), dt.minute())?;
    if seconds {
        write!(f, ":{:02}", dt.second())?;
    }
    write!(f, "{sign}{:02}:{:02}", abs / 3600, abs % 3600 / 60)
}

impl fmt::Display for QuarterHour {
    /// Berlin local time with its offset, e.g. `2026-09-14 14:00+02:00`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_berlin(f, ' ', false)
    }
}

/// The direction of a redispatch measure (BilAReM 3).
#[doc(alias = "Redispatchrichtung")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum Direction {
    /// Generation lowered (curtailment) or consumption raised: lost energy ≥ 0.
    #[doc(alias = "negativer Redispatch")]
    Negative,
    /// Generation raised or consumption lowered: lost energy ≤ 0 (Mehrarbeit).
    #[doc(alias = "positiver Redispatch")]
    Positive,
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Negative => "negative redispatch",
            Self::Positive => "positive redispatch",
        })
    }
}

/// One redispatch measure against a TR: start, exclusive end, direction, and the ramp
/// quarter hours it caused.
///
/// Chapter 3 settles every quarter hour of the balancing period (Ausgleichszeitraum,
/// chapter 2): the instructed quarter hours plus "durch die Redispatch-Maßnahme
/// verursachte Rampen vor und nach der Redispatch-Maßnahme". Name the ramps with
/// [`with_ramps`](Self::with_ramps); [`start`](Self::start), [`len`](Self::len) and
/// [`quarter_hours`](Self::quarter_hours) then cover them, and the comparison window is
/// sought outside them ("beginnt bzw. endet", 3.2.2.1).
///
/// As JSON (feature `serde`) `start` and `end` are the instruction's instants, read with
/// [`covering`](Self::covering); `ramp_before` and `ramp_after` are optional counts.
///
/// ```
/// use bilarem::{Direction, Measure};
///
/// let m = Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?;
/// assert_eq!(m.len(), 4);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[doc(alias = "Redispatch-Maßnahme")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "RawMeasure", into = "RawMeasure"))]
pub struct Measure {
    start: QuarterHour,
    last: QuarterHour,
    instructed_start: QuarterHour,
    instructed_last: QuarterHour,
    direction: Direction,
}

impl Measure {
    /// A measure from `start` to `end` (exclusive), both quarter-hour starts; for an
    /// instruction's own instants, [`Measure::covering`].
    ///
    /// # Errors
    ///
    /// [`Error::MisalignedQuarterHour`] for an unaligned instant; [`Error::EmptyMeasure`]
    /// if `end ≤ start`.
    pub fn new(start: Timestamp, end: Timestamp, direction: Direction) -> Result<Self> {
        let first = QuarterHour::new(start)?;
        let after = QuarterHour::new(end)?;
        if after <= first {
            return Err(Error::EmptyMeasure { start, end });
        }
        let last = after.prev().ok_or(Error::TimeOutOfRange)?;
        Ok(Self { start: first, last, instructed_start: first, instructed_last: last, direction })
    }

    /// The measure of an instruction valid from `start` to `end` at any instants: every
    /// quarter hour in which it is valid "vollständig oder zeitweise" counts whole (the
    /// decision's reasons, p. 26).
    ///
    /// ```
    /// use bilarem::{Direction, Measure};
    ///
    /// let m = Measure::covering("2026-09-14T12:07Z".parse()?, "2026-09-14T12:52Z".parse()?, Direction::Negative)?;
    /// assert_eq!(m, Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::EmptyMeasure`] if `end ≤ start`; [`Error::TimeOutOfRange`] at the ends of
    /// the representable range.
    pub fn covering(start: Timestamp, end: Timestamp, direction: Direction) -> Result<Self> {
        if end <= start {
            return Err(Error::EmptyMeasure { start, end });
        }
        let first = QuarterHour::containing(start)?;
        let last_instant =
            end.checked_sub(SignedDuration::from_nanos(1)).map_err(|_| Error::TimeOutOfRange)?;
        let last = QuarterHour::containing(last_instant)?;
        Ok(Self { start: first, last, instructed_start: first, instructed_last: last, direction })
    }

    /// The same measure with `before` ramp quarter hours ahead of the instruction and
    /// `after` behind it, as far as the measure caused them (chapter 2; the decision's
    /// reasons, p. 26: "soweit sie durch die Redispatch-Maßnahme verursacht worden ist").
    /// A ramp quarter hour is settled like any other: where the plant would have produced
    /// less anyway, the formula gives no lost energy. Replaces earlier ramps.
    ///
    /// ```
    /// use bilarem::{Direction, Measure};
    ///
    /// let m = Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?
    ///     .with_ramps(1, 2)?;
    /// assert_eq!(m.len(), 7);
    /// assert_eq!(m.start().to_string(), "2026-09-14 13:45+02:00");
    /// assert_eq!(m.instructed_start().to_string(), "2026-09-14 14:00+02:00");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::TimeOutOfRange`] if a ramp reaches past the representable range.
    #[doc(alias = "Rampe")]
    #[doc(alias = "Ausgleichszeitraum")]
    pub fn with_ramps(self, before: u32, after: u32) -> Result<Self> {
        let step = |q: QuarterHour, n: u32, f: fn(QuarterHour) -> Option<QuarterHour>| {
            (0..n).try_fold(q, |q, _| f(q).ok_or(Error::TimeOutOfRange))
        };
        Ok(Self {
            start: step(self.instructed_start, before, QuarterHour::prev)?,
            last: step(self.instructed_last, after, QuarterHour::next)?,
            ..self
        })
    }

    /// The first quarter hour settled: the first ramp quarter hour, else the instructed
    /// start.
    #[must_use]
    pub const fn start(&self) -> QuarterHour {
        self.start
    }

    /// The last quarter hour settled (the last ramp quarter hour, else the one in which
    /// the instruction ends).
    #[must_use]
    pub const fn last_quarter_hour(&self) -> QuarterHour {
        self.last
    }

    /// The first instructed quarter hour: when the measure begins. A market adjustment or
    /// unavailability reported at or after its start does not count (see
    /// [`settle`](crate::settle)).
    #[must_use]
    pub const fn instructed_start(&self) -> QuarterHour {
        self.instructed_start
    }

    /// The ramp quarter hours before and after the instruction.
    #[must_use]
    pub fn ramps(&self) -> (u32, u32) {
        let count = |a: QuarterHour, b: QuarterHour| u32::try_from(a.quarters_until(b)).unwrap_or(0);
        (count(self.start, self.instructed_start), count(self.instructed_last, self.last))
    }

    /// The end instant (exclusive).
    #[must_use]
    pub fn end(&self) -> Timestamp {
        self.last.end()
    }

    /// The direction.
    #[must_use]
    pub const fn direction(&self) -> Direction {
        self.direction
    }

    /// Number of quarter hours.
    #[must_use]
    #[allow(clippy::len_without_is_empty, reason = "a measure is never empty")]
    pub fn len(&self) -> usize {
        usize::try_from(self.start.quarters_until(self.last)).map_or(usize::MAX, |n| n.saturating_add(1))
    }

    /// Whether `q` lies within the measure.
    #[must_use]
    pub fn contains(&self, q: QuarterHour) -> bool {
        self.start <= q && q <= self.last
    }

    /// The quarter hours, in order.
    pub fn quarter_hours(&self) -> impl Iterator<Item = QuarterHour> + '_ {
        core::iter::successors(Some(self.start), |q| q.next()).take_while(|q| *q <= self.last)
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMeasure {
    start: Timestamp,
    end: Timestamp,
    direction: Direction,
    #[serde(default, skip_serializing_if = "is_zero")]
    ramp_before: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    ramp_after: u32,
}

#[cfg(feature = "serde")]
#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if signature")]
const fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[cfg(feature = "serde")]
impl TryFrom<RawMeasure> for Measure {
    type Error = Error;
    fn try_from(r: RawMeasure) -> Result<Self> {
        Self::covering(r.start, r.end, r.direction)?.with_ramps(r.ramp_before, r.ramp_after)
    }
}

#[cfg(feature = "serde")]
impl From<Measure> for RawMeasure {
    fn from(m: Measure) -> Self {
        let (ramp_before, ramp_after) = m.ramps();
        Self {
            start: m.instructed_start.start(),
            end: m.instructed_last.end(),
            direction: m.direction,
            ramp_before,
            ramp_after,
        }
    }
}

/// Why a TR could not feed in without restriction ("uneingeschränkt einspeisen",
/// BilAReM 1): a quarter hour with any of these is not admissible for a comparison window
/// or day, nor as `P_0`.
#[doc(alias = "Einspeiseeinschränkung")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Restriction {
    /// A redispatch measure.
    #[doc(alias = "Redispatch-Maßnahme")]
    Redispatch,
    /// A market-driven adjustment (P_mbA).
    #[doc(alias = "marktbedingte Anpassung")]
    MarketAdjustment,
    /// Unavailability (P_bean below installed).
    #[doc(alias = "Nichtbeanspruchbarkeit")]
    Unavailability,
    /// Any other limitation (permit conditions, planned or unplanned outage).
    #[doc(alias = "Leistungsbegrenzung")]
    Other,
}

/// The four kinds of plant BilAReM 1 distinguishes; fluctuating means wind and solar.
#[doc(alias = "Anlagenart")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum PlantKind {
    /// Onshore wind (§ 3 Nr. 48 EEG 2023).
    #[doc(alias = "Windenergieanlage an Land")]
    WindOnshore,
    /// Offshore wind (§ 3 Nr. 49 EEG 2023).
    #[doc(alias = "Windenergieanlage auf See")]
    WindOffshore,
    /// Solar (§ 3 Nr. 41 EEG 2023).
    #[doc(alias = "Solaranlage")]
    Solar,
    /// Everything else: hydro, biomass, CHP, storage.
    #[doc(alias = "nicht-fluktuierende Erzeugung")]
    NonFluctuating,
}

impl fmt::Display for PlantKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WindOnshore => "onshore wind",
            Self::WindOffshore => "offshore wind",
            Self::Solar => "solar",
            Self::NonFluctuating => "non-fluctuating",
        })
    }
}

impl PlantKind {
    /// Wind or solar.
    #[doc(alias = "fluktuierende Erzeugung")]
    #[must_use]
    pub const fn is_fluctuating(self) -> bool {
        !matches!(self, Self::NonFluctuating)
    }
}
