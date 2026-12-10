+++
title = "Wind-Bin"
description = "The Wind-Bin method for offshore wind (BilAReM 3.2.3.2): bins of 0.5 m/s, factors from SCADA data, substitutes, the loss factor, and a full example."
weight = 21
[extra]
group = "Rules"
chapters = "3.2.3.1, 3.2.3.2"
+++

Offshore wind farms have their own option (3.2.3.1). Instead of a comparison window next
to each measure, the **Wind-Bin method** corrects theory with factors learned over the
month: SCADA data are sorted into wind-speed bins, and each bin's mean output is compared
with the certified curve. An operator elects it by 30 November for the whole following
year, once the factors are determined and agreed with the grid operator.

## The correction factor

```text
KF_Bin  = KF_LBin × KF_V
KF_LBin = P̄_Bin ÷ P_zertLK          (≥ 0, per bin of 0.5 m/s)
KF_V    = E_Einsp ÷ ΣE_WEA            (in ]0;1[, over twelve months)
```

`KF_Bin` replaces `KF` in the [wind formula](@/docs/wind.md):

```rust
use bilarem::{Chapter, wind::{self, bin}};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let kf = bin::correction(dec!(0.95), bin::loss_factor(dec!(970), dec!(1000))?)?;
    assert_eq!(kf, dec!(0.9215));

    let r = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(1000),
        correction: wind::Correction::Bin { factor: kf },
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(121.5),
        rated_kw: dec!(5000),
    })?;
    assert_eq!(r.kwh(), dec!(200));
    assert_eq!(r.chapter(), Chapter::WIND_BIN);
    Ok(())
}
```

## Bins

Bins are 0.5 m/s wide and centred on multiples of 0.5 m/s (IEC 61400-12-1): bin 15
covers 7.25 to under 7.75 m/s.

```rust
use bilarem::wind::bin::Bin;
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    assert_eq!(Bin::of(dec!(7.6))?.index(), 15);
    assert_eq!(Bin::of(dec!(7.75))?.index(), 16); // half away from zero
    assert_eq!(Bin::of(dec!(7.6))?.centre_ms(), dec!(7.5));
    Ok(())
}
```

## The power factor of a bin

A bin's factor is valid only with **at least three value pairs and at least 30 minutes**
of valid data. With 10-minute SCADA data the two conditions coincide; with 1-minute data
three pairs are not enough. A factor below zero is clamped to zero.

```rust
use bilarem::wind::bin;
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    // Three 10-minute pairs: 30 minutes.
    assert_eq!(bin::power_factor(&[dec!(900), dec!(950), dec!(1000)], 10, dec!(1000))?, dec!(0.95));
    // Three 1-minute pairs: 3 minutes, not enough.
    assert!(bin::power_factor(&[dec!(900), dec!(950), dec!(1000)], 1, dec!(1000)).is_err());
    Ok(())
}
```

`bin::stats(samples, minutes_per_sample, curve, rated_kw)` does the grouping for a month:
it drops invalid pairs and pairs below 10 % of rated power, takes each bin's mean speed
and mean power (the *Durchschnittswertepaar*), reads the certified curve **at the bin's
mean speed**, and returns each bin with its factor, or none when the bin is underfilled.

## One factor per bin

`Factors` holds the valid `KF_LBin` of one turbine for one month. A bin given twice or a
negative factor is refused when the set is built, in any order of the list; 0 and factors
above 1 are valid. As JSON a set is a list: `[{"bin": 10, "factor": "0.95"}]`.

A month's factors stay valid for the same month of the next two years (3.2.3.2): the set of
July 2027 also serves July 2028 and July 2029.

## Substitutes

Not every bin fills every month. `Sources` names the four sets a factor may come from, and
`resolve` takes the first that has the bin, in the order the text prescribes:

1. outside cut-in and cut-out: **1**;
2. `month`: the month's own valid bin;
3. `previous_month`, then `following_month`;
4. `twelve_month_mean`: the twelve months before;
5. otherwise **1**.

The result carries its `BinSource`, so a reconciliation report can show where each
factor came from.

The text does not say what the twelve-month mean averages. Agree on one reading:

| Reading | In bilarem |
|---|---|
| the mean of the monthly factors | `Factors::twelve_month_mean(&months)` |
| one factor from all value pairs of the twelve months | `Factors::from_stats(&bin::stats(&pairs, …)?)` |

## The loss factor

`KF_V` accounts for losses inside the park: the energy fed in at the grid connection over
twelve months, divided by the sum the turbines produced. It must lie strictly between 0
and 1; anything else is refused as implausible.

## From SCADA data to lost energy

One turbine, curtailed to 600 kW for a quarter hour at 7.5 m/s:

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{Plant, Row};
use bilarem::wind::{CertifiedCurve, bin::{self, BinSource, Factors, Sample, Sources}};
use bilarem::{Direction, Measure, Method, settle};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rated = dec!(3000);
    let curve = CertifiedCurve::new(&[(dec!(3), dec!(0)), (dec!(12), dec!(3000))], dec!(3), dec!(25))?;

    // This month has no valid bin at 7.5 m/s; last month has three 10-minute pairs.
    let last_month = [dec!(1410), dec!(1425), dec!(1440)]
        .map(|kw| Sample { speed_ms: dec!(7.5), kw, valid: true });
    let sources = Sources {
        previous_month: Factors::from_stats(&bin::stats(&last_month, 10, &curve, rated)?)?,
        ..Sources::default()
    };

    let speed = dec!(7.5);
    let power = sources.resolve(speed, &curve)?;
    assert_eq!((power.factor, power.source), (dec!(0.95), BinSource::PreviousMonth));
    let kf_bin = bin::correction(power.factor, bin::loss_factor(dec!(970), dec!(1000))?)?;

    let measure = Measure::new(
        "2027-07-14T10:00+02:00".parse()?,
        "2027-07-14T10:15+02:00".parse()?,
        Direction::Negative,
    )?;
    let rows = [Row::new(measure.start())
        .theoretical(curve.theoretical_kw(speed)?)
        .wind_bin_factor(kf_bin)
        .limit(Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) })];
    let s = settle(&measure, &Plant::wind_offshore(rated), Method::WindBin, &rows)?;
    assert_eq!(s.total_kwh(), dec!(195.563)); // (0.9215 × 1500 kW − 600 kW) × ¼ h
    Ok(())
}
```
