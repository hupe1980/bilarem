# Changelog

All notable changes to this crate. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

## 0.9.0 (2026-12-22)

Follows the final BK8-26-001-A of 10 December 2026, which replaces the draft bilarem
used for late reports.

### Added

- `balancing::reimbursement`, `balancing::Prices`, `balancing::OVERHEAD_EUR_MWH`: the
  reimbursement of the balancing the grid operator does not do in the forecast model, per
  quarter hour: lost energy in MWh × (72.5 % ID-AEP + 27.5 % reBAP + 1.35 €/MWh), signed
  (BK8-26-001-A 2.2–2.6). Refused outside 01.01.2027–31.12.2031 with
  `Error::ReimbursementNotInForce`.
- Python: `bilarem.reimbursement(quarter, lost_kwh, *, id_aep, rebap)`.
- `Chapter::REIMBURSEMENT`, `Chapter::decision`: a chapter names its decision; BilAReM
  chapters display and serialize as before.

### Changed

- A market adjustment counts in each quarter hour that begins after it was reported, not
  only if reported before the measure began (BK8-26-001-A 2.5; reasons, Rn. 116, 119).
  `Settlement::ignored` lists each quarter hour in which it did not count.
- An unavailability always counts (2.5; Rn. 117), so it has no report time:
  `Row::available(kw)`, field `available_kw`; the CSV column `available_reported_at` is
  refused with the reason.
- `Ignored` is `{ quarter, value }`: only a market adjustment can be late.

### Fixed

- A market adjustment reported during a measure was ignored for the whole measure, and a
  late unavailability was not applied: both settled too much lost energy.

## 0.8.0 (2026-12-10)

### Added

- `wind::bin::Factors`: the `KF_LBin` of one period, one per bin and none below 0, checked
  when the set is built, from code or JSON. `Factors::from_stats` takes a month's bins,
  `Factors::twelve_month_mean` averages twelve months.
- `Bin::from_index`; `Bin` prints as `bin 10 (5.0 m/s)`.
- `Error::DuplicateBin`, `Error::NegativeBinFactor`, `Error::ConflictingElections`,
  `Error::NotPositive`.

### Changed

- `wind::bin::resolve` is `Sources { month, previous_month, following_month,
  twelve_month_mean }.resolve(speed, &curve)`.
- `Bin::index` is a `u32`; a negative index in JSON is refused.

### Fixed

- Two factors for one wind bin were resolved by their order in the list, and a negative
  factor was returned. Both are refused, in every source.
- Two elections of different methods for the same day were decided by their order in the
  list. `method::applicable` and `method::check` refuse them.
- `bin::stats` took samples of 0 minutes and left every bin underfilled; it refuses them.

## 0.7.0 (2026-12-06)

### Changed

- JSON input is strict throughout: every type refuses an unknown field, including a field
  of another variant (`instructed_kw` on a `toleration` limit, `from` on an `annual`
  election, `delivered_on` on `substitute` weather values).
- `wind::Correction::Bin(kf)` is `Correction::Bin { factor: kf }`, written
  `{"kind": "bin", "factor": "…"}`.

### Fixed

- `wind::Correction::Bin` could not be serialized.

## 0.6.0 (2026-12-05)

### Added

- Python: free-threaded wheels. Each platform has three: abi3 for CPython 3.11 and up,
  cp314t, and abi3t, which every CPython from 3.15 loads with or without the GIL. The
  module keeps the GIL off.
- Python: `Comparison.records()`, one mapping per differing quarter hour, and the trace
  of a settlement or a comparison in notebooks.

### Changed

- Python: glibc wheels are `manylinux_2_28` (glibc 2.28 and later).

## 0.5.0 (2026-12-05)

### Added

- **Python package** `bilarem` on PyPI: `settle` and `compare` over the case format, with
  `Decimal` and `datetime` in and out, rows and their values from CSV, pandas or polars,
  `bilarem.Error` and `bilarem.CsvError` with the chapter, the remedy and every problem;
  typed, one abi3 wheel per platform for CPython 3.11 and up.

### Changed

- The command escapes control characters in its errors: a field name from the caller's
  file can no longer reach the terminal as an escape sequence.
- Python: a value nested deeper than 16 levels is a `bilarem.Error`, and control
  characters of caller text quoted in an error are escaped.

## 0.4.0 (2026-12-05)

### Added

- `Measure::covering(start, end, direction)`: an instruction at any instants covers every
  quarter hour it touches, whole (the decision's reasons, p. 26).
- `input::m_per_s(f64)`: a wind speed from a float, to 0.01 m/s, half away from zero;
  NaN, infinities and negatives refused.

### Changed

- A measure in JSON is the instruction: `start` and `end` at any instants, read with
  `Measure::covering`. The calculator takes the instruction's times the same way.
- CSV keywords (`limit`, `restriction`) are case-insensitive, like the column names.

## 0.3.0 (2026-12-05)

### Added

- **Files** (`rows_from_csv`, `lost_energy_from_csv`): rows and the other party's lost
  energy from CSV, as German Excel saves it or with commas; every problem in one
  `Error::Csv`. `settle`'s own CSV reads back.
- **Berlin local times**: `QuarterHour` parses `2026-07-14 10:00` and `14.07.2026 10:00`;
  a time in the repeated or skipped hour is `Error::LocalTime`.
- **`Case`**: measure, plant, method and rows as one JSON value (feature `serde`).
- **The `bilarem` command** (feature `cli`, Homebrew `hupe1980/tap/bilarem`):
  `bilarem settle` and `bilarem compare` from files.
- **A calculator** on the site: the library compiled to WebAssembly, in the browser.

### Changed

- `Row::fully_measured` is now `Row::partly_measured`, default `false`, so a row read
  from JSON or CSV with an actual value is fully measured unless marked.
- JSON: unknown fields are refused; `Plant` writes `installed_kw` only where it differs
  from `rated_kw`, and `inverter_kw` only for solar.
- Unparsable time text is `Error::NotATime`, not `Error::TimeOutOfRange`.

## 0.2.0 (2026-12-05)

### Added

- **Ramps** (2, 3): `Measure::with_ramps(before, after)` settles the ramp quarter hours a
  measure caused with it; `Measure::instructed_start`, `Measure::ramps`. The trace names
  them.
- **Report times**: `Row::market(kw, reported_at)` and `Row::available(kw, reported_at)`.
  `settle` does not apply a value reported at or after the measure began and lists it in
  `Settlement::ignored()` and the trace (BK8-26-001-A draft 2.5, Rahmendokument 6.1.5).

### Changed

- `Row::market_kw` and `Row::available_kw` are now `Row::market` and `Row::available`
  of type `Reported { kw, reported_at }`.

## 0.1.0 (2026-12-05)

The settlement engine: the rules of BilAReM (BNetzA BK6-23-241, 7 May 2026) as exact,
total functions, and a measure settled in one call.

### Added

- **Settlement** (3, 6.4.3): `settle(measure, plant, method, rows)` settles one TR for one
  measure: it reports every missing row, duplicate and missing value at once
  (`Error::Rows`), derives the comparison window, day or `P_0` from the rows, applies the
  rule to each quarter hour and totals the rounded values. `Settlement` prints a trace
  table and exports CSV (`Dialect::English`, `Dialect::German` for German Excel).
  `compare(settlement, theirs)` lists the quarter hours that differ after rounding, with
  our binding term, and those present on one side only. `Plant`, `Row`, `Basis`.
- **A grid location** (3.4): `settle_location(settlements, connection_kw, fed_in)` caps
  every TR behind one grid location per quarter hour on exact values and re-totals each.
  The cut shows in the trace and the CSV (`SettledQuarter::cut_kwh`); `Location` prints
  the farm. `Error::NotOneLocation` for mixed or already capped settlements.
- **Clearing threshold** (Rahmendokument 6.1.5, draft):
  `Comparison::clearing_threshold_reached()`, `|theirs − ours| ≥ 100 kWh`.
- **Time**: `QuarterHour` (a UTC instant on a 15-minute boundary), `Measure`, `Direction`,
  `Restriction`, `PlantKind`. Days and months in Europe/Berlin, the plant factor in UTC+1.
- **The limit** (3.1): `limit::Limit` for the request, toleration and reference-profile
  cases.
- **Wind** (3.2.2): `wind::exact`, `wind::flat_rate`, `wind::comparison_window`,
  `wind::last_unrestricted` (`P_0`), and `wind::CertifiedCurve`, the certified power-curve
  lookup with linear interpolation at 0.1 m/s and both readings of "the mean" as
  `wind::Averaging`.
- **Wind-Bin** (3.2.3.2): `wind::bin` with bins of 0.5 m/s, the power factor, SCADA
  statistics, the substitute chain with its source, the loss factor and the composed
  correction.
- **Solar** (3.2.4): `solar::exact`, `solar::flat_rate`, `solar::comparison_day`,
  `solar::plant_factor`.
- **Non-fluctuating plants** (3.3): `dispatchable::exact`, `dispatchable::flat_rate`.
- **Overbuild and split** (3, 3.4): `overbuild::cap` and `split::pro_rata` with a named
  `SplitKey`; parts always sum exactly to the whole.
- **Methods** (3.2.1, 3.2.3.1, 3.3): `method::applicable` and `method::check` with the
  reason, `Election` (annual and initial), `flat_rate_switch_end`, and the Wind-Bin
  election for offshore wind.
- **Balancing** (2): `BalancingModel`, effective dates, `AssignmentNotice::validate`, the
  2.1.3 `financial_correction`.
- **Deadlines** (2.3.2, 3.2.1, 6.3.1, 6.4.3) over the `calendar::WorkingDays` trait, with
  the MaKo working-day calendar shipped as `calendar::MaKo`.
- **Results and errors**: `QuarterResult` with every term, the binding term, the limit,
  the clamp, the chapter and the rule set; one `Error` whose message names the chapter and
  the text's remedy.
- `Binding::key`, `Chapter::SOLAR_SIMPLIFIED`, `Display` for `PlantKind`.
- `round_kwh`, the one rounding (3 decimals of kWh, half away from zero), and
  `input::kw` / `input::kw_per_m2` to bring `f64` measurements in.
- Feature `serde`.

### Where bilarem departs from earlier implementations

bilarem replaces the BilAReM engines of `mako-redispatch` and metering's
`grid::ausfallarbeit`. Where they departed from the final text, the text wins:

- **The previous month is allowed** for the wind comparison window and the solar
  comparison day. The text excludes only the following month, because actual values may
  still be corrected until its 4th working day; that reason does not reach back.
- **Days and months are Berlin's**, derived from the instant. Before, they came from the
  caller's UTC offset, so a quarter hour at 00:30 on the 1st (Berlin) passed in UTC fell
  into the previous day and month.
- **The plant factor reads UTC+1** from the instant. Before, the caller had to convert;
  passing summer local time shifted every band by an hour.
- **Multiply first**: `P_VZ,ist × P_theo ÷ P_VZ,theo` and `P_VZ,ist × G_i ÷ G_VZ` are one
  quotient each. Before, the ratio was divided out first, which can flip a last digit.
- **The split key is named**: reference yield, site yield or installed capacity, as the
  text prescribes per case. Before, only installed capacity, and the parts did not
  always sum to the whole.
- **Wind-Bin election** for offshore wind: annual, by 30 November, once the bin factors
  are agreed. It was missing.
- **A Wind-Bin needs 30 minutes of valid data** as well as three pairs. Before, only the
  three pairs, which is the same for 10-minute SCADA data but not for 1-minute data.
- **The solar comparison day**: quarter hours from 10 % of rated power count in the
  means, but a day qualifies only with one *above* 10 %, as the text's two sentences say.
- **No panics**: no `expect`, checked arithmetic. Before, an irradiance of `1e-28` kW/m²
  overflowed and panicked.
- **Errors carry the remedy**, such as a neighbouring plant's theoretical values when no
  comparison window exists.
- **One rounding**, stated: `round_kwh` at the edge. Before, one engine rounded every
  quarter hour and the other not at all.

## 0.0.1 (2026-12-05)

- Name reserved; `is_planned_value_effective_date` (BilAReM 2.3.2).
