+++
title = "Deadlines"
description = "BilAReM deadlines on the MaKo working-day calendar: weather data by the 4th working day, the new-SR notice, the forecast-model pre-information and the three-month reconciliation window."
weight = 31
[extra]
group = "Process"
chapters = "2.3.2, 3.2.1, 6.3.1, 6.4.3"
+++

Four deadlines of BilAReM decide whether data still count and whether a settlement may
still change. Two of them count **working days**, which BilAReM does not define.

## Working days

bilarem counts working days through a trait, so you can plug in your own calendar:

```rust
use bilarem::calendar::{MaKo, WorkingDays};
use jiff::civil::date;

fn main() -> Result<(), bilarem::Error> {
    // 23 December 2026 + 1 working day skips Christmas Eve, Christmas and the weekend.
    assert_eq!(MaKo.add_working_days(date(2026, 12, 23), 1)?, date(2026, 12, 28));
    assert_eq!(MaKo::holiday(date(2026, 11, 18)), Some("Buß- und Bettag"));
    Ok(())
}
```

`calendar::MaKo` is the definition of the German energy market's communication rules
(BK6-24-174), which the transmission system operators' Redispatch 2.0 process documents
apply: Saturdays, Sundays, every public holiday of **any** federal state, and 24 and 31
December are not working days. It has been compared day by day, from 2000 to 2100, with
the reference implementation of the market's calendar.

```rust
use bilarem::calendar::WorkingDays;
use jiff::civil::{Date, Weekday};

/// A calendar that only skips weekends.
struct Weekdays;

impl WorkingDays for Weekdays {
    fn is_working_day(&self, d: Date) -> bool {
        !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
    }
}
```

## Weather data (3.2.1)

For the exact and simplified methods, the plant operator delivers the weather data of a
month by the end of the **4th working day of the following month**. After that the grid
operator forms substitute values, and late data no longer count.

```rust
use bilarem::calendar::MaKo;
use bilarem::deadlines::{self, WeatherOrigin};
use jiff::civil::date;

fn main() -> Result<(), bilarem::Error> {
    let day = date(2027, 1, 15);
    assert_eq!(deadlines::weather_data_due(day, &MaKo)?, date(2027, 2, 4));

    let late = WeatherOrigin::Operator { delivered_on: date(2027, 2, 5) };
    assert!(deadlines::weather_data(late, day, date(2027, 2, 10), &MaKo).is_err());
    // Substitute values only once the deadline has passed.
    assert!(deadlines::weather_data(WeatherOrigin::Substitute, day, date(2027, 2, 4), &MaKo).is_err());
    Ok(())
}
```

## New SR in the planned-value model (2.3.2)

The assignment notice for a new controllable resource is due **5 working days before
commissioning** if the grid operator was fully informed at least 10 working days before;
otherwise **5 working days after** being informed.

```rust
use bilarem::{calendar::MaKo, deadlines::new_sr_notice_due};
use jiff::civil::date;

fn main() -> Result<(), bilarem::Error> {
    let commissioning = date(2027, 3, 15);
    assert_eq!(new_sr_notice_due(commissioning, date(2027, 1, 4), &MaKo)?, date(2027, 3, 5));  // 8 March is a holiday in Berlin
    assert_eq!(new_sr_notice_due(commissioning, date(2027, 3, 13), &MaKo)?, date(2027, 3, 19));
    Ok(())
}
```

## Pre-information in the forecast model (6.3.1)

Plants in the forecast model are informed of a measure "as a rule" at least **30
minutes** before: `deadlines::FORECAST_PRE_INFORMATION`. In the planned-value model the
process defines the lead time. Information that comes late is still owed.

## The reconciliation window (6.4.3)

Lost energy is fixed, or a dissent established, by the **end of the third month after
the measure ends**. After that the reconciliation may not be reopened.

```rust
use bilarem::{Direction, Measure, deadlines};
use jiff::civil::date;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 31 January, 23:00 UTC is already 1 February in Berlin.
    let m = Measure::new("2026-01-31T23:00Z".parse()?, "2026-01-31T23:15Z".parse()?, Direction::Negative)?;
    assert_eq!(deadlines::reconciliation_ends(&m)?, date(2026, 5, 31));
    assert!(deadlines::reconciliation_open(&m, date(2026, 5, 31))?);
    Ok(())
}
```
