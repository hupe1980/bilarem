+++
title = "Results and errors"
description = "Every lost-energy result carries its terms, the binding term, the limit and the chapter; every error carries its data, the chapter and the text's remedy."
weight = 12
[extra]
group = "Concepts"
+++

Settlement is a negotiation between two parties with two systems. When their numbers
differ, the question is never just *what* the number is but *why*. bilarem answers that in
the value itself.

## Reading a result

Every lost-energy function returns a `QuarterResult`:

```rust
use bilarem::{Binding, Chapter, wind};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let r = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(2000),
        correction: wind::Correction::Ratio { actual_kw: dec!(1800), theoretical_kw: dec!(2000) },
        market_kw: Some(dec!(1400)),   // the direct marketer would have cut to 1400 kW anyway
        available_kw: Some(dec!(1600)),
        limit_kw: dec!(600),
        rated_kw: dec!(3000),
    })?;

    assert_eq!(r.kwh(), dec!(200));                 // (1400 − 600) × ¼ h
    assert_eq!(r.binding(), Binding::Market);       // the term that decided it
    assert_eq!(r.bound_kw(), dec!(1400));
    assert_eq!(r.terms().len(), 3);                 // KF·P_theo, P_mbA, P_bean, in the text's order
    assert_eq!(r.limit_kw(), dec!(600));
    assert!(!r.clamped());                          // max{0; …} did not apply
    assert_eq!(r.chapter(), Chapter::WIND_EXACT);   // BilAReM 3.2.2.1
    assert_eq!(r.rounded_kwh(), dec!(200));         // the one rounding, see round_kwh
    Ok(())
}
```

`Display` writes the same in one line, for logs and reconciliation reports:
`200 kWh (BilAReM 3.2.2.1): market adjustment (P_mbA) 1400 kW − P_lim 600 kW, × ¼ h`.
On a tie between terms, the one written first in the text's formula is named.

With the `serde` feature, results serialize with all of these fields.

## Handling an error

Functions return `bilarem::Result<T>`; there is one error type, `bilarem::Error`. It is
`#[non_exhaustive]`, carries the data needed to act on it, and its message ends with the
chapter and the remedy the text offers, or says that the text offers none:

```rust
use bilarem::{Direction, Error, Measure, wind};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-09-14T12:00Z".parse()?, "2026-09-14T13:00Z".parse()?, Direction::Negative)?;
    // A turbine that ran below 10 % of rated power all morning.
    let calm = wind::Candidate {
        quarter: "2026-09-14T11:00Z".parse()?,
        actual_kw: dec!(120),
        theoretical_kw: dec!(150),
        fully_measured: true,
        restriction: None,
    };

    match wind::comparison_window(&[calm], &measure, dec!(3000)) {
        Err(Error::NoComparisonWindow { rejections, .. }) => {
            assert_eq!(rejections.below_threshold, 1);
        }
        other => panic!("unexpected {other:?}"),
    }

    let err = wind::comparison_window(&[calm], &measure, dec!(3000)).unwrap_err();
    assert!(err.to_string().contains("(BilAReM 3.2.2.1). Remedy: the text allows the theoretical values of a neighbouring TR"));
    Ok(())
}
```

`Error::chapter()` and `Error::remedy()` give the two parts separately, for a user
interface that shows them apart.

## What is refused

bilarem refuses rather than guesses:

- **Out-of-domain input**: negative powers, misaligned quarter hours, empty measures,
  duplicate quarter hours or wind bins, a loss factor outside `]0;1[`.
- **Division by a zero divisor**: a comparison window with `P_VZ,theo = 0`, a comparison
  day with `G_VZ = 0`. The error names the symbol.
- **Overflow**: arithmetic is checked; a value too large for 28 digits is an
  `Error::Overflow` naming the chapter, never a panic.
- **Inadmissible methods and dates**: a method the text closes to the plant, a notice that
  is too short, an initial assignment not on a first of the month, two elections for one
  day, a date before 1 July 2026.

No function panics on any input. That is enforced by Clippy lints that forbid `unwrap`,
`expect`, indexing and unchecked arithmetic in the library, and tested with random
extreme values.
