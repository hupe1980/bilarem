//! Working days ("Werktage") for the deadlines, through a trait.
//!
//! BilAReM does not define "Werktag". The TSO/BDEW process draft of 06.11.2026 quotes
//! the market-communication definition of BK6-24-174 (Anlage 1a ch. 7): not Saturday or
//! Sunday, not a public holiday in any federal state, and 24.12. and 31.12. are holidays.
//! [`MaKo`] implements it; a caller who reads the text differently passes its own
//! [`WorkingDays`].

use jiff::civil::{Date, Weekday};

use crate::error::{Error, Result};

/// The longest run of non-working days a calendar may have before a search gives up.
const MAX_GAP_DAYS: u32 = 366;

/// A working-day calendar.
pub trait WorkingDays {
    /// Whether `date` is a working day.
    fn is_working_day(&self, date: Date) -> bool;

    /// The `n`-th working day after `from` (`from` itself for `n = 0`).
    ///
    /// # Errors
    ///
    /// [`Error::NoWorkingDay`] if a year passes without one; [`Error::TimeOutOfRange`].
    fn add_working_days(&self, from: Date, n: u32) -> Result<Date> {
        step(self, from, n, Date::tomorrow)
    }

    /// The `n`-th working day before `from` (`from` itself for `n = 0`).
    ///
    /// # Errors
    ///
    /// As [`WorkingDays::add_working_days`].
    fn sub_working_days(&self, from: Date, n: u32) -> Result<Date> {
        step(self, from, n, Date::yesterday)
    }

    /// The `n`-th working day of the month containing `date` (`n ≥ 1`).
    ///
    /// # Errors
    ///
    /// As [`WorkingDays::add_working_days`].
    fn nth_working_day_of_month(&self, date: Date, n: u32) -> Result<Date> {
        let before = date.first_of_month().yesterday().map_err(|_| Error::TimeOutOfRange)?;
        self.add_working_days(before, n)
    }
}

impl<T: WorkingDays + ?Sized> WorkingDays for &T {
    fn is_working_day(&self, date: Date) -> bool {
        (**self).is_working_day(date)
    }
}

fn step<C: WorkingDays + ?Sized>(
    cal: &C,
    from: Date,
    n: u32,
    next: fn(Date) -> core::result::Result<Date, jiff::Error>,
) -> Result<Date> {
    let mut d = from;
    for _ in 0..n {
        let mut gap: u32 = 0;
        loop {
            d = next(d).map_err(|_| Error::TimeOutOfRange)?;
            if cal.is_working_day(d) {
                break;
            }
            gap = gap.saturating_add(1);
            if gap > MAX_GAP_DAYS {
                return Err(Error::NoWorkingDay { from });
            }
        }
    }
    Ok(d)
}

/// The market-communication calendar (BK6-24-174 Anlage 1a ch. 7): Monday to Friday,
/// except every public holiday of any German state, and 24.12. and 31.12.
///
/// The holidays are those of mako-fristen's `BdewMaKo`, for every year (it also applies
/// state holidays introduced after 2017 to earlier years; irrelevant from 2026). The test
/// suite compares both calendars for every day from 2000 to 2100.
///
/// ```
/// use bilarem::calendar::{MaKo, WorkingDays};
/// use jiff::civil::date;
///
/// assert!(!MaKo.is_working_day(date(2027, 3, 8))); // Internationaler Frauentag (BE, MV)
/// assert_eq!(MaKo::holiday(date(2026, 11, 18)), Some("Buß- und Bettag"));
/// ```
#[doc(alias = "Werktag")]
#[doc(alias = "BdewMaKo")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MaKo;

impl MaKo {
    /// The holiday's German name if `date` is one, weekends aside.
    #[must_use]
    pub fn holiday(date: Date) -> Option<&'static str> {
        let fixed = match (date.month(), date.day()) {
            (1, 1) => Some("Neujahr"),
            (1, 6) => Some("Heilige Drei Könige"),
            (3, 8) => Some("Internationaler Frauentag"),
            (5, 1) => Some("Tag der Arbeit"),
            (8, 15) => Some("Mariä Himmelfahrt"),
            (9, 20) => Some("Weltkindertag"),
            (10, 3) => Some("Tag der Deutschen Einheit"),
            (10, 31) => Some("Reformationstag"),
            (11, 1) => Some("Allerheiligen"),
            (12, 24) => Some("Heiligabend"),
            (12, 25) => Some("1. Weihnachtstag"),
            (12, 26) => Some("2. Weihnachtstag"),
            (12, 31) => Some("Silvester"),
            _ => None,
        };
        if fixed.is_some() {
            return fixed;
        }
        if date.month() == 11 && Some(date) == buss_und_bettag(date.year()) {
            return Some("Buß- und Bettag");
        }
        let easter = easter_sunday(date.year())?;
        let offset = easter.until(date).ok()?.get_days();
        match offset {
            -2 => Some("Karfreitag"),
            1 => Some("Ostermontag"),
            39 => Some("Christi Himmelfahrt"),
            49 => Some("Pfingstsonntag"),
            50 => Some("Pfingstmontag"),
            60 => Some("Fronleichnam"),
            _ => None,
        }
    }
}

impl WorkingDays for MaKo {
    fn is_working_day(&self, date: Date) -> bool {
        !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) && Self::holiday(date).is_none()
    }
}

/// The last Wednesday before 23 November (Saxony).
fn buss_und_bettag(year: i16) -> Option<Date> {
    let mut d = Date::new(year, 11, 22).ok()?;
    while d.weekday() != Weekday::Wednesday {
        d = d.yesterday().ok()?;
    }
    Some(d)
}

/// Easter Sunday, anonymous Gregorian algorithm.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::many_single_char_names,
    reason = "the published algorithm's names; years are within ±9999, so no term overflows i32"
)]
fn easter_sunday(year: i16) -> Option<Date> {
    let y = i32::from(year);
    let a = y.rem_euclid(19);
    let b = y.div_euclid(100);
    let c = y.rem_euclid(100);
    let d = b.div_euclid(4);
    let e = b.rem_euclid(4);
    let f = (b + 8).div_euclid(25);
    let g = (b - f + 1).div_euclid(3);
    let h = (19 * a + b - d - g + 15).rem_euclid(30);
    let i = c.div_euclid(4);
    let k = c.rem_euclid(4);
    let l = (32 + 2 * e + 2 * i - h - k).rem_euclid(7);
    let m = (a + 11 * h + 22 * l).div_euclid(451);
    let month = (h + l - 7 * m + 114).div_euclid(31);
    let day = (h + l - 7 * m + 114).rem_euclid(31) + 1;
    Date::new(year, i8::try_from(month).ok()?, i8::try_from(day).ok()?).ok()
}
