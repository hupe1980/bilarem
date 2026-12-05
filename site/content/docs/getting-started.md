+++
title = "Getting started"
description = "Install bilarem and settle one Redispatch measure in one call; then the same, one rule at a time."
weight = 1
[extra]
group = "Start"
+++

## Install

```sh
cargo add bilarem rust_decimal
cargo add bilarem --features serde   # optional: Serialize/Deserialize
```

Not writing Rust? [Python](@/docs/python.md) has the same rules, and the
[command and the calculator](@/docs/data.md) settle from files.

bilarem needs Rust 1.85 or later. It depends on [`rust_decimal`](https://docs.rs/rust_decimal)
for exact arithmetic and [`jiff`](https://docs.rs/jiff) for time, nothing else. The
examples use `rust_decimal_macros::dec!` for literals.

## The model in one paragraph

A **measure** (*Redispatch-Maßnahme*) runs over whole quarter hours and goes in one
**direction**: negative redispatch lowers generation, positive raises it. For each
quarter hour of the measure and each **technical resource** (TR, a plant or unit), the
lost energy `W_A,i` is the difference between what the plant *would* have produced and
the **limit** it was held to, times a quarter of an hour. What it would have produced
depends on the plant type and the settlement **method**. `settle` does this for one TR
and one measure; underneath, there is one function per formula.

## Settle a curtailed wind turbine

A 3 MW onshore turbine is curtailed for an hour. The grid operator has the turbine's
measured output for the day, and its theoretical output from wind speed and the certified
power curve.

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{Basis, Plant, Row};
use bilarem::{Direction, Measure, Method, QuarterHour, Restriction, settle};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?;
    // The operator was told to stay at or below 500 kW and fed in 480 kW.
    let limit = Limit::Request { actual_kw: dec!(480), instructed_kw: dec!(500) };
    let mut theoretical = [dec!(2000), dec!(2100), dec!(2200), dec!(2000)].into_iter();

    // One row per quarter hour from 10:00 to 14:00 UTC.
    let first: QuarterHour = "2026-09-14T10:00Z".parse()?;
    let rows: Vec<Row> = std::iter::successors(Some(first), |q| q.next())
        .take(16)
        .map(|q| match measure.contains(q) {
            true => Row::new(q)
                .actual(dec!(480))
                .restricted(Restriction::Redispatch)
                .theoretical(theoretical.next().unwrap_or_default())
                .limit(limit),
            false => Row::new(q).actual(dec!(1350)).theoretical(dec!(1500)),
        })
        .collect();

    let s = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::Exact, &rows)?;
    let Basis::Window(window) = s.basis() else { unreachable!() };
    assert_eq!(window.correction_factor()?, dec!(0.9));
    assert_eq!(s.total_kwh(), dec!(1367.5));
    println!("{s}");
    Ok(())
}
```

Three things happened that you did not have to code:

- The **comparison window**: `settle` skipped the quarter hours inside the measure, took
  the four just before it (nearer than those after), and checked each was fully measured,
  unrestricted and at least 10 % of rated power.
- The **formula**: `P_VZ,ist × P_theo,i` multiplied before dividing by `P_VZ,theo`,
  capped at rated power, minus the limit `max{480; 500}`, times ¼ h.
- The **total**: each quarter hour rounded once to 3 decimals of kWh, then summed.

The trace says why, line by line:
`2026-09-14 14:00+02:00  KF·P_theo  1800  500  325.000`. More in
[Settling a measure](@/docs/settlement.md).

## The same, one rule at a time

`settle` is built from public functions; call them directly when you need one quarter
hour, a basis on its own, or a step `settle` does not take (the overbuild cap across
TRs):

```rust
use bilarem::{Direction, Measure, QuarterHour, wind};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?;
    let first: QuarterHour = "2026-09-14T11:00Z".parse()?;
    let candidates: Vec<wind::Candidate> = std::iter::successors(Some(first), |q| q.next())
        .take(4)
        .map(|quarter| wind::Candidate {
            quarter,
            actual_kw: dec!(1350),
            theoretical_kw: dec!(1500),
            fully_measured: true,
            restriction: None,
        })
        .collect();
    let window = wind::comparison_window(&candidates, &measure, dec!(3000))?;
    let r = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(2000),
        correction: (&window).into(),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(500),
        rated_kw: dec!(3000),
    })?;
    assert_eq!(r.kwh(), dec!(325));
    // 325 kWh (BilAReM 3.2.2.1): corrected theoretical output (KF·P_theo) 1800 kW − P_lim 500 kW, × ¼ h
    println!("{r}");
    Ok(())
}
```

## Which function for which plant

All of these run through `settle`; the table names the function underneath.

| Plant and method | Function | Guide |
|---|---|---|
| Wind, exact or simplified | `wind::exact` with `wind::comparison_window` | [Wind](@/docs/wind.md) |
| Wind, flat-rate | `wind::flat_rate` with `wind::last_unrestricted` | [Wind](@/docs/wind.md) |
| Offshore wind, Wind-Bin | `wind::exact` with `Correction::Bin` from `wind::bin` | [Wind-Bin](@/docs/wind-bin.md) |
| Solar, exact or simplified | `solar::exact` with `solar::comparison_day` | [Solar](@/docs/solar.md) |
| Solar, flat-rate | `solar::flat_rate` | [Solar](@/docs/solar.md) |
| Everything else | `dispatchable::exact`, `dispatchable::flat_rate` | [Non-fluctuating plants](@/docs/non-fluctuating.md) |
| Several TRs behind one connection | `settle_location`, on `overbuild::cap` | [Overbuild and split](@/docs/overbuild-and-split.md) |

Not sure which method applies? [`method::applicable`](@/docs/methods.md) tells you, with
the reason.

## Next

- [Settling a measure](@/docs/settlement.md): rows, basis, issues, trace and CSV.
- [Time](@/docs/time.md): why a `QuarterHour` is an instant, and where Berlin time enters.
- [Lost energy](@/docs/lost-energy.md): the shape every formula shares, and the limit.
- [Results and errors](@/docs/results-and-errors.md): reading a result, handling a refusal.
