# bilarem

> **Experimental.** Pre-1.0: APIs can change. Test with your counterparties before
> production use.

[![crates.io](https://img.shields.io/crates/v/bilarem.svg)](https://crates.io/crates/bilarem)
[![PyPI](https://img.shields.io/pypi/v/bilarem.svg)](https://pypi.org/project/bilarem/)
[![docs.rs](https://img.shields.io/docsrs/bilarem)](https://docs.rs/bilarem)
[![CI](https://github.com/hupe1980/bilarem/actions/workflows/ci.yml/badge.svg)](https://github.com/hupe1980/bilarem/actions/workflows/ci.yml)
[![MSRV 1.85](https://img.shields.io/badge/MSRV-1.85-informational)](https://blog.rust-lang.org/2025/02/20/Rust-1.85.0.html)
[![License](https://img.shields.io/crates/l/bilarem.svg)](#license)

**Redispatch 2.0 settlement for Rust**: the lost energy (*Ausfallarbeit*) of every
curtailed quarter hour, computed exactly as the German regulator's rules say, with the
reason attached.

Since 1 July 2026, grid operators in Germany settle curtailed and raised generation under
**BilAReM**, the *Bilanzierungs- und Ausfallarbeitsregelungen für den Redispatch* of the
Bundesnetzagentur (BK6-23-241, 7 May 2026). `bilarem` settles a measure in one call,
prints a trace the other party can check, and finds where your numbers and theirs differ.

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{Dialect, Plant, Row};
use bilarem::{Direction, Measure, Method, QuarterHour, Restriction, settle};
use rust_decimal_macros::dec;

// A 3 MW wind turbine held at 600 kW for one hour.
let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T11:00+02:00".parse()?, Direction::Negative)?;

// The hour before ran at 90 % of its theoretical output …
let hour_before: QuarterHour = "2026-07-14T09:00+02:00".parse()?;
let mut rows: Vec<Row> = std::iter::successors(Some(hour_before), |q| q.next())
    .take(4)
    .map(|q| Row::new(q).actual(dec!(900)).theoretical(dec!(1000)))
    .collect();
// … and inside the measure we know the theoretical output and the limit.
let held = Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) };
for (q, theoretical) in measure.quarter_hours().zip([dec!(2000), dec!(2100), dec!(3500), dec!(1000)]) {
    rows.push(Row::new(q).actual(dec!(600)).restricted(Restriction::Redispatch).theoretical(theoretical).limit(held));
}

let settlement = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows)?;
assert_eq!(settlement.total_kwh(), dec!(1297.5));
println!("{settlement}");                           // the trace below
let csv = settlement.to_csv(Dialect::German);       // opens in German Excel
# assert!(csv.contains("rated_cap;3000;600;0,000;600,000"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

```text
Lost energy of one onshore wind TR, simplified method (vereinfachte Spitzabrechnung) (BilAReM 3.2.2.2)
Measure: 2026-07-14 10:00+02:00 to 2026-07-14 11:00+02:00, negative redispatch, 4 quarter hours
Basis: comparison window before the measure, 2026-07-14 09:00+02:00 to 2026-07-14 10:00+02:00: P_VZ,ist 900 kW / P_VZ,theo 1000 kW, KF 0.9
Rule set: BilAReM 2026 (BK6-23-241, 07.05.2026)

Quarter hour            Binding               kW      P_lim kW           kWh
2026-07-14 10:00+02:00  KF·P_theo           1800           600       300.000
2026-07-14 10:15+02:00  KF·P_theo           1890           600       322.500
2026-07-14 10:30+02:00  P_nenn              3000           600       600.000
2026-07-14 10:45+02:00  KF·P_theo            900           600        75.000
Total                                                               1297.500
```

`compare(&settlement, &their_values)` lists where the other party's numbers differ, with
the term that decided yours, and whether the 100 kWh clearing threshold is reached.
Without Rust, the same comes from [Python](https://hupe1980.github.io/bilarem/docs/python/)
(`pip install bilarem`), and from files: the `bilarem` command and the
[browser calculator](https://hupe1980.github.io/bilarem/calculator/) read a JSON case
and the CSV German Excel saves.
`settle_location` caps every TR behind one grid connection (3.4). Each rule is also a
plain function (`wind::exact`, `method::check`, …) for one quarter hour or one decision.

## Why bilarem

- **One call per measure.** `settle` checks the rows (every gap, duplicate and missing
  value in one report), derives the comparison window, day or `P_0`, applies the rule to
  each quarter hour and totals the rounded values.
- **The text, not an interpretation of it.** Every formula of chapter 3 (wind, Wind-Bin,
  solar, non-fluctuating plants, overbuild) and the rules around it (methods and
  elections, the balancing models, the deadlines) are implemented as written. Where the
  text allows two readings, you choose; nothing is defaulted silently.
- **Exact.** [`rust_decimal`](https://docs.rs/rust_decimal) throughout, one quotient per
  formula multiplied first, and one rounding at the edge: [`round_kwh`], 3 decimals of
  kWh, half away from zero.
- **Never panics.** Checked arithmetic everywhere; an overflow is an [`Error`] that names
  the chapter. Clippy denies `unwrap`, `expect`, indexing and unchecked arithmetic in the
  library, and 10,000-case property tests feed it extreme values.
- **Explains itself.** A [`QuarterResult`] carries every term of the minimum, the binding
  one, the limit, and whether the text's `max{0; …}` clamped it. An [`Error`] carries its
  data, the chapter, and the remedy the text offers.
- **Time done right.** A [`QuarterHour`] is a UTC instant. Days and months are read in
  Europe/Berlin (92- and 100-quarter-hour days included), the solar plant factor in UTC+1
  all year, as the text requires.
- **Small.** Two runtime dependencies (`rust_decimal`, `jiff`), no I/O, no clock, no
  async; compiles to WebAssembly, which is how the calculator runs in the browser.

## Install

```sh
cargo add bilarem
cargo add bilarem --features serde   # JSON in and out; unknown fields are errors
```

Python, with `Decimal` and `datetime` in and out, and rows from CSV, pandas or polars
([Python](https://hupe1980.github.io/bilarem/docs/python/)):

```sh
pip install bilarem
```

The command, to settle and compare from files:

```sh
brew install hupe1980/tap/bilarem         # macOS and Linux
cargo install bilarem --features cli      # anywhere Rust runs

bilarem settle case.json --rows rows.csv --csv-de > ausfallarbeit.csv
bilarem compare case.json theirs.csv --rows rows.csv   # exit 1 if they differ
```

The files are described in
[Files, command line and calculator](https://hupe1980.github.io/bilarem/docs/data/);
[`examples/data`](https://github.com/hupe1980/bilarem/tree/main/examples/data) holds the
example above.

## What is covered

| BilAReM | Rule | In bilarem |
|---|---|---|
| 2, 3, 6.4.3 | One measure of one TR, ramps included: settle, trace, CSV, reconcile, clearing threshold | [`settlement`](https://docs.rs/bilarem/latest/bilarem/settlement/) |
| 3.4 | Every TR behind one grid location, capped at the connection | [`settle_location`](https://docs.rs/bilarem/latest/bilarem/fn.settle_location.html) |
| | Rows and the other party's values from CSV, the case as JSON | [`rows_from_csv`](https://docs.rs/bilarem/latest/bilarem/settlement/fn.rows_from_csv.html), [`Case`](https://docs.rs/bilarem/latest/bilarem/struct.Case.html) |
| 2, 2.1.3, 2.3.2 | Balancing models, financial correction, assignment notice | [`balancing`](https://docs.rs/bilarem/latest/bilarem/balancing/) |
| BK8-26-001-A 2 | Forecast-model reimbursement: mixed price (ID-AEP, reBAP) plus overhead; late market adjustments per quarter hour | [`reimbursement`](https://docs.rs/bilarem/latest/bilarem/balancing/fn.reimbursement.html), [`Ignored`](https://docs.rs/bilarem/latest/bilarem/settlement/struct.Ignored.html) |
| 3, 3.1 | Sign convention, the limit `P_lim` | [`Direction`], [`limit`](https://docs.rs/bilarem/latest/bilarem/limit/) |
| 3.2.1, 3.2.3.1, 3.3 | Which method applies on a day, elections | [`method`](https://docs.rs/bilarem/latest/bilarem/method/) |
| 3.2.2 | Wind: exact, simplified, flat-rate, comparison window, `P_0`, certified power curve | [`wind`](https://docs.rs/bilarem/latest/bilarem/wind/) |
| 3.2.3.2 | Offshore Wind-Bin: bins, power factors, substitutes, twelve-month mean, loss factor | [`wind::bin`](https://docs.rs/bilarem/latest/bilarem/wind/bin/) |
| 3.2.4 | Solar: exact, simplified, flat-rate, comparison day, plant factor | [`solar`](https://docs.rs/bilarem/latest/bilarem/solar/) |
| 3.3.1, 3.3.2 | Non-fluctuating plants | [`dispatchable`](https://docs.rs/bilarem/latest/bilarem/dispatchable/) |
| 3, 3.1, 3.4 | Splitting a value onto plants, the overbuild cap | [`split`](https://docs.rs/bilarem/latest/bilarem/split/), [`overbuild`](https://docs.rs/bilarem/latest/bilarem/overbuild/) |
| 2.3.2, 3.2.1, 6.3.1, 6.4.3 | Weather-data deadline, new-SR notice, reconciliation window | [`deadlines`](https://docs.rs/bilarem/latest/bilarem/deadlines/), [`calendar`](https://docs.rs/bilarem/latest/bilarem/calendar/) |

German terms are search aliases in the API docs: search for *Ausfallarbeit*,
*Vergleichszeitraum* or *Anlagenfaktor*. The
[glossary](https://docs.rs/bilarem/latest/bilarem/glossary/) maps every term and symbol.

## Not covered

`bilarem` computes; it does not exchange. The Redispatch 2.0 messages and processes
(Abruf, Aktivierung, MaKo deadlines of chapters 4 and 5), reading MSCONS, the weather and
physics behind `P_theo` and `G_i` (hub-height wind speed, the module plane: the
[`renewables`](https://crates.io/crates/renewables) crate), and compensation in euros
beyond the formulas of 2.1.3 and BK8-26-001-A belong to the systems around it.

## Documentation

- **Guides**, with the background of every rule: <https://hupe1980.github.io/bilarem>
- **API reference**: <https://docs.rs/bilarem>
- **Changes**: [CHANGELOG.md](https://github.com/hupe1980/bilarem/blob/main/CHANGELOG.md)

## Minimum supported Rust version

Rust 1.85 (edition 2024). Raising it is a minor-version change.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Nothing here is legal advice. The binding text is the Bundesnetzagentur's decision
BK6-23-241 and its annex.

[`round_kwh`]: https://docs.rs/bilarem/latest/bilarem/fn.round_kwh.html
[`Error`]: https://docs.rs/bilarem/latest/bilarem/enum.Error.html
[`QuarterResult`]: https://docs.rs/bilarem/latest/bilarem/struct.QuarterResult.html
[`QuarterHour`]: https://docs.rs/bilarem/latest/bilarem/struct.QuarterHour.html
[`Direction`]: https://docs.rs/bilarem/latest/bilarem/enum.Direction.html
