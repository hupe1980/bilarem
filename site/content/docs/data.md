+++
title = "Files, command line and calculator"
description = "Settle from files without writing Rust: the JSON case (strict: an unknown field is an error), the rows CSV German Excel saves, the other party's values, the bilarem command and the browser calculator."
weight = 3
[extra]
group = "Start"
+++

A settlement needs four things: the measure, the plant, the method and one row per
quarter hour. In files they are a small JSON case and a CSV of the rows. The library
reads both, the `bilarem` command settles them, and the [calculator](@/calculator.md)
does the same in your browser.

## The case

```json
{
  "measure": {"start": "2026-07-14T10:00+02:00", "end": "2026-07-14T11:00+02:00", "direction": "negative"},
  "plant": {"kind": "wind_onshore", "rated_kw": "3000"},
  "method": "simplified"
}
```

| Field | Values |
|---|---|
| `measure` | the instruction's `start` and `end` with offset, each quarter hour it touches counted whole; `direction` `negative` or `positive`; optional `ramp_before`, `ramp_after` (quarter hours) |
| `plant` | `kind` `wind_onshore`, `wind_offshore`, `solar`, `non_fluctuating`; `rated_kw`; `installed_kw` if it differs; `inverter_kw` for solar only |
| `method` | `exact`, `simplified`, `flat_rate`, `wind_bin` |
| `rows` | optional: rows as JSON, named as the CSV columns below |

Numbers are strings, so no digit is lost. An unknown field is an error, not ignored,
and so is a field the chosen `case` or `kind` does not read. In
Rust this is `Case` (feature `serde`): `serde_json::from_str::<Case>(text)?.settle()`.

## The rows

```text
quarter;actual_kw;restriction;theoretical_kw;limit;instructed_kw
14.07.2026 09:00;900;;1000;;
14.07.2026 10:00;600;redispatch;2000;request;600
```

| Column | Value |
|---|---|
| `quarter` | required: the start, `2026-07-14T10:00+02:00`, `2026-07-14 10:00` or `14.07.2026 10:00` (Berlin) |
| `actual_kw` | `P_ist,i`, measured |
| `partly_measured` | `true` if the actual value is a substitute or partial |
| `restriction` | `redispatch`, `market_adjustment`, `unavailability`, `other` (any case) |
| `theoretical_kw`, `irradiance_kw_m2`, `planned_kw`, `wind_bin_factor` | as the method needs |
| `limit` | `request` (reads `actual_kw`, `instructed_kw`), `toleration` (`actual_kw`), `reference_profile` (`instructed_kw`) |
| `instructed_kw` | the instruction's `P_max` or `P_min` |
| `market_kw`, `market_reported_at` | `P_mbA,i` and when it was reported |
| `available_kw`, `available_reported_at` | `P_bean,i` and when it was reported |

Only `quarter` is required; leave out the columns you do not have. Semicolons with
decimal commas, as German Excel saves "CSV (Trennzeichen-getrennt)", or commas with
decimal points. A thousands separator (`1.500,5`) is refused rather than guessed. A
Berlin time in the hour repeated in October, or skipped in March, is refused: write the
offset. Every problem is reported at once, by line, field and column, without repeating
the text found there.

```rust
use bilarem::settlement::{Plant, rows_from_csv};
use bilarem::{Direction, Measure, Method, settle};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rows = rows_from_csv("quarter;actual_kw;limit;instructed_kw\n14.07.2026 09:45;500;;\n14.07.2026 10:00;;reference_profile;300\n")?;
    let measure = Measure::new("14.07.2026 10:00".parse::<bilarem::QuarterHour>()?.start(), "2026-07-14T10:15+02:00".parse()?, Direction::Negative)?;
    let s = settle(&measure, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows)?;
    assert_eq!(s.total_kwh(), dec!(50));
    Ok(())
}
```

## Their values

`lost_energy_from_csv` reads the other party's lost energy per quarter hour: a column
`quarter_hour`, `quarter` or `Viertelstunde`, and a column `lost_energy_kwh`, `kwh` or
`Ausfallarbeit kWh`; other columns are ignored. bilarem's own CSV export reads back, so
two parties using bilarem compare files directly.

## The command

```sh
cargo install bilarem --features cli        # or: brew install hupe1980/tap/bilarem
bilarem settle case.json --rows rows.csv    # the trace
bilarem settle case.json --rows rows.csv --csv-de > ausfallarbeit.csv
bilarem compare case.json theirs.csv --rows rows.csv
```

`--csv`, `--csv-de` and `--json` choose the output; `-` reads a file from standard input.
`compare` exits 0 when the values agree, 1 when they differ, 2 on an error, so a script
can check a batch of settlements. The output is the library's, character for character.

## The calculator

The [calculator](@/calculator.md) runs the library compiled to WebAssembly in the page:
enter plant, method and measure, paste or open the rows and, optionally, their values.
It shows the trace and the comparison and offers both CSVs. The page sends nothing and
works offline once loaded.

## Next

- [Reconciliation](@/docs/reconciliation.md): reading the comparison.
