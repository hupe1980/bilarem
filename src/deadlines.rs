//! The deadlines BilAReM sets: weather data (3.2.1), the new-SR notice (2.3.2), the
//! forecast-model pre-information (6.3.1) and the end of the reconciliation (6.4.3).

use jiff::civil::Date;
use jiff::{SignedDuration, ToSpan};

use crate::calendar::WorkingDays;
use crate::error::{Error, Result};
use crate::time::Measure;

/// In the forecast model the pre-information reaches supplier and operator "in der Regel"
/// at least 30 minutes before the measure (6.3.1); late information is still owed. In the
/// planned-value model the process documents set the time.
#[doc(alias = "Vorab-Information")]
pub const FORECAST_PRE_INFORMATION: SignedDuration = SignedDuration::from_mins(30);

/// The deadline for weather data or reference-plant data in the exact and simplified
/// methods: the end of the **4th working day of the following month** (3.2.1).
///
/// `day` is any day of the measure's month.
///
/// ```
/// use bilarem::calendar::MaKo;
/// use bilarem::deadlines::weather_data_due;
/// use jiff::civil::date;
///
/// // November 2026 starts on a Sunday: working days 2, 3, 4, 5 November.
/// assert_eq!(weather_data_due(date(2026, 10, 14), &MaKo)?, date(2026, 11, 5));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::NoWorkingDay`], [`Error::TimeOutOfRange`].
#[doc(alias = "Wetterdaten")]
pub fn weather_data_due(day: Date, calendar: &impl WorkingDays) -> Result<Date> {
    calendar.add_working_days(day.last_of_month(), 4)
}

/// Where the weather data of a month come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "RawWeatherOrigin", into = "RawWeatherOrigin"))]
pub enum WeatherOrigin {
    /// Delivered by the plant operator on this day.
    Operator {
        /// Day of delivery.
        delivered_on: Date,
    },
    /// Substitute values formed by the grid operator ("Ersatzwerte").
    #[doc(alias = "Ersatzwerte")]
    Substitute,
}

/// The JSON form of [`WeatherOrigin`]. Serde ignores `deny_unknown_fields` on a unit
/// variant of an internally tagged enum, so `Substitute` is an empty struct variant here.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields, tag = "origin", rename_all = "snake_case")]
enum RawWeatherOrigin {
    Operator { delivered_on: Date },
    Substitute {},
}

#[cfg(feature = "serde")]
impl From<RawWeatherOrigin> for WeatherOrigin {
    fn from(raw: RawWeatherOrigin) -> Self {
        match raw {
            RawWeatherOrigin::Operator { delivered_on } => Self::Operator { delivered_on },
            RawWeatherOrigin::Substitute {} => Self::Substitute,
        }
    }
}

#[cfg(feature = "serde")]
impl From<WeatherOrigin> for RawWeatherOrigin {
    fn from(origin: WeatherOrigin) -> Self {
        match origin {
            WeatherOrigin::Operator { delivered_on } => Self::Operator { delivered_on },
            WeatherOrigin::Substitute => Self::Substitute {},
        }
    }
}

/// Whether the weather basis of a month is admissible on `today` (3.2.1): the operator's
/// data only if delivered by the deadline, the grid operator's substitute values only
/// after it.
///
/// # Errors
///
/// [`Error::WeatherDataLate`], [`Error::SubstituteBeforeDeadline`], and those of
/// [`weather_data_due`].
pub fn weather_data(
    origin: WeatherOrigin,
    day: Date,
    today: Date,
    calendar: &impl WorkingDays,
) -> Result<()> {
    let due = weather_data_due(day, calendar)?;
    match origin {
        WeatherOrigin::Operator { delivered_on } if delivered_on > due => {
            Err(Error::WeatherDataLate { delivered_on, due })
        }
        WeatherOrigin::Substitute if today <= due => Err(Error::SubstituteBeforeDeadline { due }),
        _ => Ok(()),
    }
}

/// The latest day of the assignment notice for a **new** SR in the planned-value model
/// (2.3.2): 5 working days before the first TR's commissioning if the grid operator had
/// all information at least 10 working days before, else 5 working days after it had all
/// information.
///
/// ```
/// use bilarem::calendar::MaKo;
/// use bilarem::deadlines::new_sr_notice_due;
/// use jiff::civil::date;
///
/// let commissioning = date(2027, 3, 15);
/// assert_eq!(new_sr_notice_due(commissioning, date(2027, 1, 4), &MaKo)?, date(2027, 3, 5));
/// assert_eq!(new_sr_notice_due(commissioning, date(2027, 3, 13), &MaKo)?, date(2027, 3, 19));
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::NoWorkingDay`], [`Error::TimeOutOfRange`].
pub fn new_sr_notice_due(
    commissioning: Date,
    informed_on: Date,
    calendar: &impl WorkingDays,
) -> Result<Date> {
    if informed_on <= calendar.sub_working_days(commissioning, 10)? {
        calendar.sub_working_days(commissioning, 5)
    } else {
        calendar.add_working_days(informed_on, 5)
    }
}

/// The last day by which the lost energy of a measure is fixed, or the dissent
/// established: the end of the **3rd month after the measure ends** (6.4.3). After it the
/// reconciliation may not be restarted.
///
/// The month is the Berlin month of the measure's last quarter hour.
///
/// ```
/// use bilarem::{Direction, Measure, deadlines::reconciliation_ends};
/// use jiff::civil::date;
///
/// let m = Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?;
/// assert_eq!(reconciliation_ends(&m)?, date(2026, 12, 31));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`Error::TimeOutOfRange`].
#[doc(alias = "Abstimmung der Ausfallarbeit")]
pub fn reconciliation_ends(measure: &Measure) -> Result<Date> {
    let last = measure.last_quarter_hour().berlin_date();
    last.first_of_month()
        .checked_add(3.months())
        .map(|d| d.last_of_month())
        .map_err(|_| Error::TimeOutOfRange)
}

/// Whether the reconciliation of `measure` may still run on `today` (6.4.3).
///
/// # Errors
///
/// [`Error::TimeOutOfRange`].
pub fn reconciliation_open(measure: &Measure, today: Date) -> Result<bool> {
    Ok(today <= reconciliation_ends(measure)?)
}
