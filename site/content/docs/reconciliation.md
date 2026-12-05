+++
title = "Reconciliation"
description = "Compare your Redispatch settlement with the other party's lost energy per quarter hour: the differing quarter hours, the ones missing on either side, why, and whether the 100 kWh clearing threshold is reached."
weight = 32
[extra]
group = "Process"
+++

Grid operator and plant operator compute the lost energy of the same measure from their
own systems and must agree. BilAReM gives them until three months after the end of the
measure's month to correct it ([6.4.3](@/docs/deadlines.md)); finding *where* the two
differ is the slow part. `compare` does it.

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{Plant, Row};
use bilarem::{Direction, Measure, Method, QuarterHour, compare, settle};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T10:45+02:00".parse()?, Direction::Negative)?;
    let limit = Limit::ReferenceProfile { instructed_kw: dec!(300) };
    let mut rows = vec![Row::new("2026-07-14T09:45+02:00".parse()?).actual(dec!(1200))];
    rows.extend(measure.quarter_hours().map(|q| Row::new(q).limit(limit)));
    let ours = settle(&measure, &Plant::non_fluctuating(dec!(2000)), Method::FlatRate, &rows)?;

    // The plant operator's values: one differs, one is missing, one is outside the measure.
    let q = |s: &str| s.parse::<QuarterHour>();
    let theirs = [
        (q("2026-07-14T10:00+02:00")?, dec!(225)),
        (q("2026-07-14T10:15+02:00")?, dec!(230.0004)),
        (q("2026-07-14T10:45+02:00")?, dec!(225)),
    ];
    let c = compare(&ours, &theirs)?;
    assert!(!c.agrees());
    assert_eq!(c.differences.len(), 1);
    assert_eq!(c.differences[0].difference_kwh, dec!(5));
    assert_eq!(c.missing_theirs, [q("2026-07-14T10:30+02:00")?]);
    assert_eq!(c.missing_ours.len(), 1);
    assert!(!c.clearing_threshold_reached()); // 5 kWh apart
    println!("{c}");
    Ok(())
}
```

```text
Differ by +5.000 kWh: theirs 680.000 kWh, ours 675.000 kWh
Clearing threshold of 100 kWh per TR and measure not reached: accept the values rather than start a clearing (Rahmendokument 6.1.5, draft)

Quarter hour                Ours kWh    Theirs kWh         Δ kWh  Our binding
2026-07-14 10:15+02:00       225.000       230.000        +5.000  last unrestricted quarter hour (P_0)

Missing on their side:
  2026-07-14 10:30+02:00

Missing on our side:
  2026-07-14 10:45+02:00  225.000 kWh
```

## What it compares

- **Rounded values.** Both sides are rounded with `round_kwh` first, so values that differ
  only below 0.0005 kWh agree, and a difference is one the series would show.
- **Signed `theirs − ours`.** Positive means they claim more.
- **Our binding term** for each difference: if ours is bound by `P_0` and theirs is higher,
  check which quarter hour they took as `P_0`; if ours is capped at rated power, check
  their cap.
- **Both one-sided sets.** Quarter hours of our measure they did not send, and theirs
  outside our measure (often a measure boundary read differently).
- **Totals** over everything each side has.

A quarter hour they send twice is an error (`DuplicateQuarterHour`): which of the two they
meant is theirs to say. `agrees()` is true only with no difference and nothing missing;
`println!("{c}")` then prints one line, `Agreed: … kWh on both sides`.

Reading their values (MSCONS, CSV, an API) is outside bilarem; `compare` takes
`(QuarterHour, Decimal)` pairs.

## Worth a clearing?

The process documents of the TSOs and BDEW set a clearing threshold: to reject the values
sent and make a counter-proposal, "sollte der Unterschied in der Ausfallarbeit je TR und
Maßnahme mindestens 100 kWh betragen" (Rahmendokument zur Umsetzung des Redispatch 2.0,
6.1.5). `c.clearing_threshold_reached()` answers it: `|theirs − ours| ≥ 100 kWh` over the
comparison's totals, which are one TR and one measure. The printed comparison says it in
its second line. The Rahmendokument is a consultation draft (06.11.2026); the threshold
is `settlement::CLEARING_THRESHOLD_KWH` and changes with the adopted text.

A clearing also needs a ground. Valid grounds in 6.1.5 include:

- master data (wrong installed or rated power, wrong method, wrong power curve, wrong
  dispatch variant),
- a wrong actual load profile,
- a wrong calculation (unavailability or market adjustment not or wrongly applied, wrong
  unrestricted quarter hour, comparison window or day),
- a different certified power curve,
- different weather data, if delivered on time,
- a wrong plant factor,
- dispatch information the other side did not have.

Not a ground: weather data, unavailability or market adjustments sent late or not at all.
Late data are not used for the settlement in the first place.

bilarem cannot tell the ground from two series of kWh. The binding term of each difference
points to where to look: `P_0` points to the unrestricted quarter hour, `KF·P_theo` to the
comparison window or the weather data, `P_bean` and `P_mbA` to unavailability and market
adjustments.
