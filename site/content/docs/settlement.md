+++
title = "Settling a measure"
description = "Settle a redispatch measure in one call, for one plant or a wind farm behind one connection: rows, basis, every input problem at once, trace and CSV."
weight = 2
[extra]
group = "Start"
+++

`settle(measure, plant, method, rows)` does for one TR and one measure what the rules of
chapter 3 ask for: check the data, find the comparison basis, apply the formula to every
quarter hour, total. Each quarter hour is exactly what the rule function returns for the
same inputs; `settle` adds no rule of its own.

## The plant

```rust
use bilarem::settlement::Plant;
use rust_decimal_macros::dec;

let turbine = Plant::wind_onshore(dec!(3000)); // P_nenn 3 MW
let park = Plant::wind_offshore(dec!(9500));
let pv = Plant::solar(dec!(1000), dec!(950)); // P_inst 1 MWp, P_WR 950 kW
let chp = Plant::non_fluctuating(dec!(2000));
// P_inst of the flat-rate methods, where it differs from P_nenn:
let repowered = Plant::wind_onshore(dec!(3000)).with_installed_kw(dec!(3200));
```

Rated power caps the exact methods and sets the 10 % threshold of the comparison window
and day; installed capacity is `P_inst` of the flat-rate methods; the inverter power is
`P_WR` of solar.

## The rows

One `Row` per quarter hour, around and inside the measure, in any order. Set what you
have:

| Setter | Value | Needed |
|---|---|---|
| `actual(kw)` | measured mean `P_ist,i`, fully measured | candidates for the basis |
| `partly_measured()` | the actual value is a substitute or partial (field `partly_measured`) | excludes it from a wind window and from `P_0` |
| `restricted(r)` | why the TR could not feed in freely | excludes it; `Restriction::Redispatch` also marks a solar measure day |
| `theoretical(kw)` | `P_theo,i` | wind: inside the measure, and for window candidates |
| `irradiance(kw_m2)` | `G_i` | solar exact and simplified: inside, and for day candidates |
| `planned(kw)` | `P_plan,i` | non-fluctuating exact: inside |
| `limit(Limit)` | how `P_lim,i` is set | every method: inside |
| `market(kw, reported_at)` | `P_mbA,i`, and when the grid operator received it | optional bound; only in quarter hours that begin after the report |
| `available(kw)` | `P_bean,i` | optional bound; always |
| `wind_bin_factor(f)` | `KF_Bin` | Wind-Bin: inside |

Outside the measure a missing value only means the row is not a candidate. Inside it, a
missing value is an error.

## Every problem at once

Real data have gaps. `settle` checks all rows before it computes and returns one
`Error::Rows` with every problem, sorted by quarter hour:

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{IssueKind, Plant, Row};
use bilarem::{Direction, Error, Measure, Method, QuarterHour, settle};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T10:30+02:00".parse()?, Direction::Negative)?;
    let q: QuarterHour = "2026-07-14T10:00+02:00".parse()?;
    // 10:00 lacks its theoretical output; 10:15 has no row.
    let rows = [Row::new(q).limit(Limit::Toleration { actual_kw: dec!(600) })];

    let Err(Error::Rows { issues }) = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::Exact, &rows) else {
        panic!("expected the issues");
    };
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].kind, IssueKind::MissingValue("theoretical_kw"));
    assert_eq!(issues[1].kind, IssueKind::MissingRow);
    Ok(())
}
```

The error prints as one line: `2 problems in the rows: 2026-07-14 10:00+02:00 lacks
theoretical_kw; 2026-07-14 10:15+02:00 has no row. Remedy: …`.

## The basis

| Method | Basis | From |
|---|---|---|
| Wind exact, simplified | `Basis::Window` | rows with an actual and a theoretical value ([Wind](@/docs/wind.md)) |
| Solar exact, simplified | `Basis::Day` | rows with an actual value and irradiance; every other day with a `Redispatch` row is a measure day ([Solar](@/docs/solar.md)) |
| Wind and non-fluctuating flat-rate | `Basis::LastUnrestricted` | the last fully measured, unrestricted row before the measure |
| Solar flat-rate | `Basis::PlantFactor` | the plant-factor table |
| Non-fluctuating exact | `Basis::Plan` | each row's plan |
| Wind-Bin | `Basis::WindBin` | each row's `KF_Bin` ([Wind-Bin](@/docs/wind-bin.md)) |

When no window or day exists, `settle` returns the rule's error with the remedy the text
offers, never a partial result.

## Ramps

An instruction that starts or ends inside a quarter hour counts each quarter hour it
touches whole (the decision's reasons, p. 26): `Measure::covering(start, end, direction)`
takes the instruction's own instants.

A measure is settled over its balancing period: the instructed quarter hours plus the
ramps it caused before and after (BilAReM 2). Name them:
`Measure::new(start, end, direction)?.with_ramps(1, 1)?`. Each ramp quarter hour needs a
row with its limit, like an instructed one, and the comparison window is sought outside
the ramps. A ramp the plant would have run anyway costs nothing: the formula gives 0.

## Late reports

A market adjustment counts in a quarter hour only if it reached the grid operator before
that quarter hour began; so it is set with the time it was reported. Each quarter hour is
judged on its own, not by when the measure began. Where it does not count, the energy
stays lost energy, `settlement.ignored()` lists the quarter hour, and the trace prints it:

```text
Not applied, reported after the quarter hour began: P_mbA 1000 kW in 2026-07-14 10:30+02:00, reported 2026-07-14 10:30:00+02:00
```

An unavailability always counts, whenever and whether it was reported: it has no time.

Both rules are BK8-26-001-A 2.5 (10.12.2026): "Marktbedingte Abregelungen werden dabei nur
berücksichtigt, sofern sie vor Beginn der betroffenen Viertelstunde an den Netzbetreiber
gemeldet wurden." bilarem applies them in both balancing models
([readings](@/docs/readings.md)).

## Which method

`settle` takes the method; it refuses only a method the plant kind does not have (Wind-Bin
outside offshore wind, the simplified method for a non-fluctuating plant). Which method
applies on a day, after elections and the 2028 flat-rate end, is
[`method::check`](@/docs/methods.md):

```rust,ignore
let method = method::check(&facts, &elections, Method::Simplified, measure.start().berlin_date())?.method;
let settlement = settle(&measure, &plant, method, &rows)?;
```

## The total

`total_kwh()` is the sum of each quarter hour's lost energy rounded with `round_kwh`, the
values the parties exchange as quarter-hour series. The unrounded values stay in
`quarters()`. For several TRs behind one connection, see
[below](#several-trs-behind-one-connection).

## Trace and CSV

`println!("{settlement}")` prints the trace: plant kind, method and chapter, the measure,
the basis with its quarter hours and means, the rule set, one line per quarter hour
(Berlin time with offset, binding term, its value, the limit, kWh to 3 decimals) and the
total.

`settlement.to_csv(Dialect::German)` writes semicolons, decimal commas and German headers,
which German Excel opens without an import dialog; `Dialect::English` writes commas and
points. Quarter hours are RFC 3339 instants with their Berlin offset, so the repeated hour
in October is unambiguous; the binding term is an ASCII key (`corrected_theoretical`,
`rated_cap`, …). No field is caller text, so none needs quoting and none can start a
spreadsheet formula. The library writes no file: what you do with the string is yours.

```text
Viertelstunde;Bindender Term;Wert kW;P_lim kW;Kappung kWh;Ausfallarbeit kWh
2026-07-14T10:00:00+02:00;corrected_theoretical;1800;600;0,000;300,000
2026-07-14T10:15:00+02:00;corrected_theoretical;1890;600;0,000;322,500
2026-07-14T10:30:00+02:00;rated_cap;3000;600;0,000;600,000
2026-07-14T10:45:00+02:00;corrected_theoretical;900;600;0,000;75,000
```

Rows also read from the CSV German Excel saves (`rows_from_csv`), and with the `serde`
feature a whole case reads from JSON and a settlement serializes with every term: see
[Files, command line and calculator](@/docs/data.md).

## Several TRs behind one connection

A wind farm often has more turbines than its grid connection carries. BilAReM 3.4 caps
their lost energy per quarter hour at `P_anschl × ¼ h − feed-in over the grid location`
and cuts the excess pro rata to installed capacity. Settle each TR, then pass the
settlements, the connection capacity and the feed-in per quarter hour of the measure to
`settle_location`:

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{Plant, Row};
use bilarem::{Direction, Measure, Method, settle, settle_location};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T10:30+02:00".parse()?, Direction::Negative)?;
    let tr = |installed, p0| {
        let mut rows = vec![Row::new("2026-07-14T09:45+02:00".parse().unwrap()).actual(p0)];
        let to_zero = Limit::Request { actual_kw: dec!(0), instructed_kw: dec!(0) };
        rows.extend(measure.quarter_hours().map(|q| Row::new(q).limit(to_zero)));
        settle(&measure, &Plant::wind_onshore(installed), Method::FlatRate, &rows)
    };
    let a = tr(dec!(3000), dec!(2400))?; // 600 kWh per quarter hour
    let b = tr(dec!(1000), dec!(800))?; // 200 kWh per quarter hour

    // A 3 MW connection; 100 kWh fed in over the grid location in each quarter hour.
    let fed_in: Vec<_> = measure.quarter_hours().map(|q| (q, dec!(100))).collect();
    let farm = settle_location(&[a, b], dec!(3000), &fed_in)?;
    assert_eq!(farm.quarters()[0].cap_kwh, dec!(650));
    assert_eq!(farm.trs()[0].total_kwh(), dec!(975)); // 2 × 487.5
    assert_eq!(farm.trs()[1].total_kwh(), dec!(325)); // 2 × 162.5
    println!("{farm}");
    Ok(())
}
```

```text
Lost energy of 2 TRs behind one grid location, connection 3000 kW (BilAReM 3.4)
Measure: 2026-07-14 10:00+02:00 to 2026-07-14 10:30+02:00, negative redispatch, 2 quarter hours
TR 1: onshore wind, 3000 kW installed, flat-rate method (Pauschal-Abrechnung): 1200.000 kWh before the cut, 975.000 kWh after
TR 2: onshore wind, 1000 kW installed, flat-rate method (Pauschal-Abrechnung): 400.000 kWh before the cut, 325.000 kWh after

Quarter hour              Fed in kWh       Cap kWh    Before kWh       Cut kWh
2026-07-14 10:00+02:00       100.000       650.000       800.000       150.000
2026-07-14 10:15+02:00       100.000       650.000       800.000       150.000
Total after the cut: 1300.000 kWh
```

The cut is made on the exact values; each TR's total is then re-taken from its rounded
capped values. `farm.trs()` are ordinary settlements: each prints with a `Cut kWh` column
and its connection in the header, exports the cut in the CSV (`cut_kwh`, `Kappung kWh`),
and compares by the capped values, which are what the other party sends. Settlements of
different measures, one already capped, or feed-in missing for a quarter hour of the
measure are refused, every feed-in problem at once.

## Next

- [Reconciliation](@/docs/reconciliation.md): compare your settlement with the other
  party's values.
