+++
title = "Solar"
description = "Lost energy of solar plants under BilAReM: the exact and simplified methods with the comparison day, and the flat-rate method with the plant-factor table in UTC+1."
weight = 22
[extra]
group = "Rules"
chapters = "3.2.4.1, 3.2.4.2, 3.2.4.3"
+++

A curtailed solar plant's lost energy follows the sun. The exact and simplified methods
scale the plant's output on a nearby **comparison day** by the irradiance in the quarter
hour; the flat-rate method uses a fixed **plant factor** per time of day and season.

## The formula (3.2.4.1)

```text
W_A,i = max{ 0 ; ( min{ P_VZ,ist × G_i ÷ G_VZ ; P_WR ; P_mbA,i ; P_bean,i } − P_lim,i ) × ¼ h }
```

`G_i` is the irradiance on the module plane in the quarter hour (measured at the plant for
the exact method; from a provider, such as Heliosat-2 satellite data, for the simplified
method 3.2.4.2). `P_VZ,ist` and `G_VZ` are the comparison day's means. The scaled output is
capped at rated power, and the inverter power `P_WR` bounds it like the other terms.

```rust
use bilarem::{Binding, solar};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let r = solar::exact(&solar::ExactInputs {
        irradiance_kw_m2: dec!(0.6),
        reference: solar::Reference { actual_kw: dec!(800), irradiance_kw_m2: dec!(0.4) },
        inverter_kw: dec!(1000),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(200),
        rated_kw: dec!(1400),
    })?;
    assert_eq!(r.kwh(), dec!(200)); // min{1200; 1000} − 200, × ¼ h
    assert_eq!(r.binding(), Binding::Inverter);
    Ok(())
}
```

Converting horizontal irradiance to the module plane is physics, not part of the rule;
pass `G_i` already on the module plane.

## The comparison day

The comparison day (*Vergleichstag*) is the **last day before** or the **first day after**
the measure on which the plant was not subject to a measure; the nearer wins, a tie goes
to the day before. Like the wind window, it may not lie in the month after the month in
which the measure starts. The previous month is allowed. Days are Berlin calendar days.

Two thresholds apply, and the text words them differently:

- **Which quarter hours count** in the means: those without unavailability or market
  adjustment with at least 10 % of rated power ("mindestens").
- **Which day qualifies**: one with a quarter hour of **more than** 10 % ("mehr als"); a
  darker day is stepped over.

```rust
use bilarem::{Direction, Measure, QuarterHour, solar};
use jiff::civil::date;
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new("2026-06-14T10:00Z".parse()?, "2026-06-14T11:00Z".parse()?, Direction::Negative)?;
    let at = |s: &str, kw, g| -> Result<solar::Candidate, bilarem::Error> {
        Ok(solar::Candidate { quarter: s.parse::<QuarterHour>()?, actual_kw: kw, irradiance_kw_m2: g, restriction: None })
    };
    let candidates = [
        at("2026-06-12T10:00Z", dec!(900), dec!(0.9))?,
        at("2026-06-12T11:00Z", dec!(700), dec!(0.7))?,
        at("2026-06-13T10:00Z", dec!(800), dec!(0.8))?, // the 13th had a measure too
    ];
    let day = solar::comparison_day(&candidates, &measure, &[date(2026, 6, 13)], dec!(1000))?;
    assert_eq!(day.date, date(2026, 6, 12));
    assert_eq!((day.actual_kw, day.irradiance_kw_m2), (dec!(800), dec!(0.8)));
    Ok(())
}
```

Pass the days on which other measures affected the plant as `measure_days`; the measure's
own days are excluded automatically.

## The flat-rate method (3.2.4.3)

```text
W_A,i = max{ 0 ; ( min{ AF × P_inst ; P_WR ; P_mbA,i ; P_bean,i } − P_lim,i ) × ¼ h }
```

The plant factor `AF` comes from a table of time bands, **in UTC+1 all year**:

| Season (UTC+1) | 0.0000 | 0.2456 / 0.2796 | 0.6189 / 0.5030 | 0.2456 / 0.2796 |
|---|---|---|---|---|
| Summer, 1 March – 31 October | 19:00–06:00 | 06:00–09:00 | 09:00–15:00 | 15:00–19:00 |
| Winter, 1 November – end of February | 16:45–09:00 | 09:00–10:00 | 10:00–14:00 | 14:00–16:45 |

```rust
use bilarem::{Binding, solar};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let r = solar::flat_rate(&solar::FlatRateInputs {
        quarter: "2026-06-15T11:00Z".parse()?, // 12:00 UTC+1: factor 0.6189
        installed_kw: dec!(1000),
        inverter_kw: dec!(700),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(100),
    })?;
    assert_eq!(r.kwh(), dec!(129.725)); // (618.9 − 100) × ¼ h
    assert_eq!(r.binding(), Binding::PlantFactor);
    Ok(())
}
```

`solar::plant_factor(quarter)` gives the factor alone. 3.2.1 refers to the solar flat-rate
method as "3.2.3.3"; it is 3.2.4.3.
