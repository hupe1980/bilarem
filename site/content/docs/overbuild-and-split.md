+++
title = "Overbuild and split"
description = "Capping the lost energy of several plants behind one grid connection (BilAReM 3.4), and splitting a market-location value onto its plants with a named key."
weight = 24
[extra]
group = "Rules"
chapters = "3, 3.1, 3.4"
+++

Plants and meters do not always line up one to one. Several technical resources may share
one grid connection, and one meter may measure several resources. BilAReM handles both
with a pro-rata rule; bilarem makes both exact to the last digit.

## The overbuild cap (3.4)

When more capacity is built behind a connection than the connection can carry
(*Überbauung*), the plants together could never have fed in more than the connection
allows. The sum of their lost energy is capped at

```text
P_anschl × ¼ h − feed-in over the grid location in the quarter hour
```

and the excess is cut from the plants **pro rata to installed capacity**. A plant is not
cut below zero; its remaining share goes to the others, again pro rata.

```rust
use bilarem::overbuild::{self, Part};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let parts = [
        Part { lost_kwh: dec!(100), installed_kw: dec!(2000) },
        Part { lost_kwh: dec!(50), installed_kw: dec!(1000) },
    ];
    // A 400 kW connection, 10 kWh still fed in: room for 90 kWh of lost energy.
    let capped = overbuild::cap(&parts, dec!(400), dec!(10))?;
    assert_eq!(capped.cap_kwh, dec!(90));
    assert_eq!(capped.parts, [dec!(60), dec!(30)]); // 60 kWh excess, cut 2 : 1
    Ok(())
}
```

Apply the cap per quarter hour after computing each plant's lost energy, and round
afterwards. For whole settlements, `settle_location` does exactly this for every quarter
hour of a measure and returns each TR's capped settlement; see
[Several TRs behind one connection](@/docs/settlement.md#several-trs-behind-one-connection).

The draft process documents (Rahmendokument 6.1.4) add an optional variant whose sum
also counts the limit and the actual output of the TRs without lost energy. BilAReM 3.4
has no such term; bilarem implements 3.4 as fixed.

## Splitting a value onto plants (3, 3.1)

Where one market location carries several technical resources, its measured value is
split onto them. The text names the key by case: for wind, the **reference yield** or the
**site yield** (*Referenzertrag*, *Standortertrag*); for solar and other plants, the
**installed capacity**. Unavailability is reflected in the weights. bilarem makes you name
the key, and the parts always sum exactly to the whole:

```rust
use bilarem::split::{self, SplitKey};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let s = split::pro_rata(dec!(100), SplitKey::InstalledCapacity, &[dec!(1), dec!(1), dec!(1)])?;
    assert_eq!(s.parts.iter().sum::<Decimal>(), dec!(100));
    assert_eq!(s.key, SplitKey::InstalledCapacity);
    Ok(())
}
```

Each share is kept to 10⁻¹² kWh, nine orders of magnitude below the settlement rounding;
the largest weight takes what is left, so no digit is lost. The overbuild cap distributes
its cuts the same way.
