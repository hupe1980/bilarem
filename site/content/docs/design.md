+++
title = "Design"
description = "How bilarem is built: exact decimals, checked arithmetic, no panics, instants for time, two dependencies, the serde feature, and how it is verified."
weight = 41
[extra]
group = "Reference"
+++

bilarem produces the number both parties of a settlement get when they follow the text.

## Principles

- **Exact.** Every quantity is a `rust_decimal::Decimal`: 28 significant digits, no binary
  fractions. A formula computes one quotient, multiplied first. Floating-point values enter
  only through `input::kw`, `input::kw_per_m2` and `input::m_per_s`, which take the
  shortest decimal form of the float and round once.
- **Total.** Every function returns a value or an `Error` for every input; none panics.
  Arithmetic is checked, loops are bounded, inputs out of the text's domain are refused.
  Clippy lints deny `unwrap`, `expect`, `panic`, indexing and unchecked arithmetic in the
  library.
- **Pure.** No I/O, no clock, no environment, no global state; enforced by Clippy's
  disallowed-methods list. "Today" is always a parameter.
- **Cited.** Every public function names its chapter. Results and errors carry the
  chapter at run time.
- **One rounding.** Rules never round; `round_kwh` does, once.
- **Small.** Two runtime dependencies, `rust_decimal` and `jiff` (with the Europe/Berlin
  time zone compiled in). No `unsafe`.

## Names

Identifiers are English; every German term of the text is a search alias in the API
documentation, and the [glossary](@/docs/glossary.md) maps them. Symbols such as
`P_lim,i` appear verbatim in docs, results and errors, so a settlement report can be
checked against the text line by line.

## The `serde` feature

With `features = ["serde"]`, inputs, results and value types implement `Serialize` and
`Deserialize`. Decimals serialize as strings, so no digit is lost in JSON; instants as
RFC 3339. Enums use `snake_case` tags. A `QuarterHour`, `Measure` or `Plant` is validated
when it is deserialized, and an unknown field is an error.

`features = ["cli"]` adds the `bilarem` command over the same contract
([Files, command line and calculator](@/docs/data.md)). No feature changes a number.

## Verification

- **Worked cases** for every rule, with expected values from production settlement engines
  and from the text.
- **Properties**, 10,000 random cases each: no input panics, including the extremes of the
  decimal type; signs and clamps follow the direction; more limit never means more lost
  energy; the order of a list never matters; splits and caps conserve exactly.
- **An independent recomputation** of the formulas in Python's `decimal` module, written
  from the text: 400 cases per formula, Wind-Bin included, compared one by one.
- **The calendar**, compared with the market's reference implementation on every day from
  2000 to 2100.
- **Daylight saving**: the 92- and 100-quarter-hour days.
- **Docs**: every example on this site and in the API docs is compiled and run in CI, the
  Python ones against the built wheel on Linux, macOS and Windows.

## Platforms

bilarem builds on stable Rust from 1.85 and on `wasm32-unknown-unknown`: the
[calculator](@/calculator.md) is the same code running in the browser. The
[Python package](@/docs/python.md) is the same code again, built with PyO3.
