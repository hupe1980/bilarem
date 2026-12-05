+++
title = "Wind"
description = "Lost energy of onshore and offshore wind under BilAReM: exact and simplified methods, the comparison window and correction factor, the certified power curve, and the flat-rate method with P_0."
weight = 20
[extra]
group = "Rules"
chapters = "3.2.2.1, 3.2.2.2, 3.2.2.3"
+++

A curtailed wind turbine's lost energy is what the wind would have let it produce, less
what the measure allowed. The wind is measured (exact method) or taken from a provider or
a reference plant (simplified method); the turbine's **certified power curve** turns it into
a theoretical output; and a **correction factor** from nearby unrestricted quarter hours
adjusts that theory to how this turbine actually performs.

## The formula (3.2.2.1)

```text
W_A,i = max{ 0 ; ( min{ KF × P_theo,i ; P_mbA,i ; P_bean,i } − P_lim,i ) × ¼ h }
KF    = P_VZ,ist ÷ P_VZ,theo
```

`KF × P_theo,i` above rated power is not plausible and is capped there; the result then
names `Binding::RatedCap`. The simplified method (3.2.2.2) is the same formula with wind
from another source, so it uses the same function.

bilarem computes `KF × P_theo,i` as **one quotient**, `P_VZ,ist × P_theo,i ÷ P_VZ,theo`.
The text introduces `KF` as its own symbol only for readability; multiplying first
avoids carrying a rounded ratio into the product.

```rust
use bilarem::{Binding, wind};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let r = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(2000),
        correction: wind::Correction::Ratio { actual_kw: dec!(1000), theoretical_kw: dec!(3000) },
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(0),
        rated_kw: dec!(5000),
    })?;
    assert_eq!(r.rounded_kwh(), dec!(166.667)); // 1000 × 2000 ÷ 3000 × ¼ h
    assert_eq!(r.binding(), Binding::CorrectedTheoretical);
    Ok(())
}
```

## The comparison window

`P_VZ,ist` and `P_VZ,theo` are the means over the **comparison window**
(*Vergleichszeitraum*): the four contiguous quarter hours nearest to the measure in which
the turbine

- was fully measured,
- fed in without restriction (no redispatch, other limitation, unavailability or market
  adjustment),
- produced at least 10 % of its rated power,

lying either **before the measure starts** or **after it ends**. The nearer side wins; on
a tie, the window before. Quarter hours of the **month after** the month in which the
measure starts may not be used, because actual values can still be corrected until the
4th working day of that month. The previous month is allowed.

```rust
use bilarem::{Direction, Measure, QuarterHour, wind};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A measure at 00:00–00:15 on 1 July (Berlin); the nearest window is on 30 June.
    let measure = Measure::new("2026-06-30T22:00Z".parse()?, "2026-06-30T22:15Z".parse()?, Direction::Negative)?;
    let mut q: QuarterHour = "2026-06-30T20:00Z".parse()?;
    let mut candidates = Vec::new();
    for _ in 0..8 {
        if !measure.contains(q) {
            candidates.push(wind::Candidate {
                quarter: q, actual_kw: dec!(900), theoretical_kw: dec!(1000),
                fully_measured: true, restriction: None,
            });
        }
        q = q.next().ok_or("end of time")?;
    }
    let w = wind::comparison_window(&candidates, &measure, dec!(1000))?;
    assert_eq!(w.side, wind::Side::Before);
    assert_eq!(w.quarters[3].to_string(), "2026-06-30 23:45+02:00");
    assert_eq!(w.correction_factor()?, dec!(0.9));
    Ok(())
}
```

Candidates may come in any order; a quarter hour passed twice is refused. When no window
exists, the error counts the candidates rejected by each cause and names the text's
remedy: the theoretical values of a **neighbouring turbine** for the four quarter hours
before or after the measure.

## The certified power curve

`P_theo,i` comes from the turbine's **certified** power curve (Anlage 2 Nr. 5 EEG 2023) as
published, read at the wind speed with intermediate steps "linear zu interpolieren" to
0.1 m/s. A speed from an `f64` (SCADA, the `renewables` crate) enters through
`input::m_per_s`, to 0.01 m/s, so both parties read the same number. Where no certified curve exists, the text points to the curve of FGW TR 6
Anhang C; you pass whichever applies.

```rust
use bilarem::wind::{Averaging, CertifiedCurve};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    // Published points (m/s, kW), cut-in 3 m/s, cut-out 25 m/s.
    let curve = CertifiedCurve::new(&[(dec!(3), dec!(0)), (dec!(12), dec!(3000))], dec!(3), dec!(25))?;
    assert_eq!(curve.theoretical_kw(dec!(7.5))?, dec!(1500));  // linear between points
    assert_eq!(curve.theoretical_kw(dec!(7.54))?, dec!(1500)); // speed read at 0.1 m/s
    assert_eq!(curve.theoretical_kw(dec!(26))?, dec!(0));      // above cut-out

    // From several speed samples in one quarter hour, name the reading:
    let speeds = [dec!(10), dec!(20)];
    assert_eq!(curve.quarter_hour_kw(&speeds, Averaging::CurveAtMeanSpeed)?, dec!(3000));
    assert_eq!(curve.quarter_hour_kw(&speeds, Averaging::MeanOfCurve)?.round_dp(1), dec!(2666.7));
    Ok(())
}
```

The text does not say whether the quarter-hour mean is the curve at the mean speed or the
mean of the curve over the samples. The two differ where the curve bends, so bilarem has
no default: you pass `Averaging`. For the simplified method the data carry one speed per
quarter hour and the two readings agree.

The curve itself (density corrections, hub-height extrapolation, forecasts) is physics and
not part of the rule; bilarem only reads the certified points. The wind speed at hub
height comes from the [`renewables`](https://crates.io/crates/renewables) crate or the
weather provider.

## The flat-rate method (3.2.2.3)

Turbines settled flat-rate carry forward `P_0`, their output in the **last fully
measured, unrestricted quarter hour before the measure**:

```text
W_A,i = max{ 0 ; ( min{ P_0 ; P_inst ; P_mbA,i ; P_bean,i } − P_lim,i ) × ¼ h }
```

```rust
use bilarem::{Binding, Direction, Measure, wind};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-06-15T12:00Z".parse()?, "2026-06-15T13:00Z".parse()?, Direction::Negative)?;
    let history = [wind::Candidate {
        quarter: "2026-06-15T11:45Z".parse()?, actual_kw: dec!(2500), theoretical_kw: dec!(0),
        fully_measured: true, restriction: None,
    }];
    let p0 = wind::last_unrestricted(&history, &measure)?;

    let r = wind::flat_rate(&wind::FlatRateInputs {
        last_unrestricted_kw: p0.actual_kw,
        installed_kw: dec!(2000),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(200),
    })?;
    assert_eq!(r.kwh(), dec!(450)); // (2000 − 200) × ¼ h: installed capacity binds
    assert_eq!(r.binding(), Binding::Installed);
    Ok(())
}
```

No 10 % threshold and no month bound apply to `P_0`. The text gives `P_0` "in kWh"; it is
a power in kW, as the same definition in 3.3.2 says.
