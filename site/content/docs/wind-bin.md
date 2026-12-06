+++
title = "Wind-Bin"
description = "The Wind-Bin method for offshore wind (BilAReM 3.2.3.2): bins of 0.5 m/s, the power factor from SCADA data, the substitute chain, the loss factor and the composed correction factor."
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

## Substitutes

Not every bin fills every month. `bin::resolve` finds the factor for a quarter hour's wind
speed, in the order the text prescribes:

1. outside cut-in and cut-out: **1**;
2. the month's own valid bin;
3. the **previous month**'s, then the **following month**'s;
4. the **twelve-month mean** (you supply it per bin; the text does not say whether
   factors or pairs are pooled);
5. otherwise **1**.

The result carries its `BinSource`, so a reconciliation report can show where each
factor came from.

## The loss factor

`KF_V` accounts for losses inside the park: the energy fed in at the grid connection over
twelve months, divided by the sum the turbines produced. It must lie strictly between 0
and 1; anything else is refused as implausible.
