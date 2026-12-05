+++
title = "Time"
description = "Quarter hours as UTC instants, settlement days and months in Europe/Berlin, the solar plant factor in UTC+1, and the two daylight-saving days."
weight = 10
[extra]
group = "Concepts"
chapters = "1, 3.2.2.1, 3.2.4.1, 3.2.4.3"
+++

BilAReM reads time three ways. A quarter hour is a span of 15 minutes; which **day** and
**month** it belongs to is German legal time, because the comparison window may not reach
into the following month and the comparison day is a calendar day; and the solar
**plant-factor table** is written in UTC+1 all year round. Mixing these up moves
quarter hours into the wrong month or shifts a whole band of the table by an hour.
bilarem takes instants and does every conversion itself.

## A quarter hour is an instant

```rust
use bilarem::QuarterHour;

fn main() -> Result<(), bilarem::Error> {
    // Any RFC 3339 offset is accepted; the value is the instant.
    let a: QuarterHour = "2026-09-30T22:30Z".parse()?;
    let b: QuarterHour = "2026-10-01T00:30+02:00".parse()?;
    assert_eq!(a, b);

    // Displayed in Berlin time, with the offset so that it is never ambiguous.
    assert_eq!(a.to_string(), "2026-10-01 00:30+02:00");
    assert_eq!(a.berlin_date(), jiff::civil::date(2026, 10, 1)); // October, not September

    // Starts must lie on a quarter hour.
    assert!("2026-09-30T22:31Z".parse::<QuarterHour>().is_err());
    Ok(())
}
```

`QuarterHour::containing(instant)` rounds an instant down to its quarter hour, for data
stamped mid-interval.

## Days and months are Berlin's

The market's periods are German legal time; the messages carrying the data use UTC. A
quarter hour that starts at 22:30 UTC on 30 September is 00:30 on 1 October in Berlin, so
it belongs to October. Settlement code that takes the month from a UTC date puts it into
September, and from there into the wrong comparison window. bilarem derives the Berlin
date from the instant (`QuarterHour::berlin_date`), wherever a rule speaks of a day or a
month:

- the comparison window and comparison day may not use the **month after** the month in
  which the measure starts (3.2.2.1, 3.2.4.1);
- a solar comparison day is a Berlin calendar day;
- the reconciliation window ends three months after the Berlin month of the measure's
  last quarter hour (6.4.3).

## The plant factor reads UTC+1

The solar flat-rate method multiplies installed capacity by a plant factor `AF` from a
table of time bands (3.2.4.3). The table's clock is UTC+1 all year: in summer, 06:00 in
the table is 07:00 in Berlin. `solar::plant_factor` converts the instant to UTC+1 itself,
for the season as well as the band.

```rust
use bilarem::{QuarterHour, solar};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    // 07:30 Berlin summer time is 06:30 UTC+1: the morning band.
    let q: QuarterHour = "2026-06-15T05:30Z".parse()?;
    assert_eq!(solar::plant_factor(q), dec!(0.2456));
    Ok(())
}
```

## Daylight-saving days

The day clocks go forward has 92 quarter hours, the day they go back 100. A measure is a
span of instants, so its length is always right, and the repeated hour in October is two
different quarter hours:

```rust
use bilarem::{Direction, Measure, QuarterHour};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let day = Measure::new("2026-10-24T22:00Z".parse()?, "2026-10-25T23:00Z".parse()?, Direction::Negative)?;
    assert_eq!(day.len(), 100);

    let first: QuarterHour = "2026-10-25T00:30Z".parse()?;
    let second: QuarterHour = "2026-10-25T01:30Z".parse()?;
    assert_eq!(first.to_string(), "2026-10-25 02:30+02:00");
    assert_eq!(second.to_string(), "2026-10-25 02:30+01:00");
    Ok(())
}
```

## Measures

`Measure::new(start, end, direction)` takes the first quarter hour's start and the end,
exclusive; an empty or misaligned measure is refused. `quarter_hours()` iterates it,
`contains(q)` tests membership, `last_quarter_hour()` gives the last one.
