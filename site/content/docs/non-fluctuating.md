+++
title = "Non-fluctuating plants"
description = "Lost energy and extra energy of dispatchable plants (hydro, biomass, CHP, storage) under BilAReM 3.3: the exact method from planning data and the flat-rate method with P_0."
weight = 23
[extra]
group = "Rules"
chapters = "3.3, 3.3.1, 3.3.2"
+++

Every plant that is not wind or solar is **non-fluctuating** in BilAReM's sense: hydro,
biomass, combined heat and power, storage. Such a plant can be lowered or raised, so lost
energy has a sign: positive for curtailment, negative (**extra energy**, *Mehrarbeit*) when
a measure made it produce more.

Plants in the planned-value model are settled exactly from their **planning data**; plants
in the forecast model flat-rate from their last unrestricted quarter hour, or exactly on
request if their ex-ante data are correct.

## Exact (3.3.1)

```text
negative redispatch:  W_A,i = max{ 0 ; (P_plan,i − P_lim,i) × ¼ h }
positive redispatch:  W_A,i = min{ 0 ; (P_plan,i − P_lim,i) × ¼ h }
```

`P_plan,i` is the planned operation: the last ex-ante planning data sent before the call.

```rust
use bilarem::{Direction, dispatchable};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    // Lowered from a planned 1000 kW to 400 kW: 150 kWh lost.
    assert_eq!(dispatchable::exact(dec!(1000), dec!(400), Direction::Negative)?.kwh(), dec!(150));
    // Raised from a planned 400 kW to 1000 kW: 150 kWh extra.
    assert_eq!(dispatchable::exact(dec!(400), dec!(1000), Direction::Positive)?.kwh(), dec!(-150));
    // A positive measure that lowered the plant gives nothing.
    assert!(dispatchable::exact(dec!(1000), dec!(400), Direction::Positive)?.clamped());
    Ok(())
}
```

## Flat-rate (3.3.2)

```text
negative redispatch:  W_A,i = max{ 0 ; ( min{ P_0 ; P_bean,i } − P_lim,i ) × ¼ h }
positive redispatch:  W_A,i = min{ 0 ; ( P_0 − min{ P_lim,i ; P_bean,i } ) × ¼ h }
```

Available power `P_bean,i` changes sides with the direction: when curtailed, the plant
could not have produced more than was available; when raised, it could not have been
raised beyond it.

```rust
use bilarem::{Direction, dispatchable};
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    let lowered = dispatchable::flat_rate(dec!(1200), Some(dec!(1100)), dec!(300), Direction::Negative)?;
    assert_eq!(lowered.kwh(), dec!(200));
    let raised = dispatchable::flat_rate(dec!(400), Some(dec!(800)), dec!(1000), Direction::Positive)?;
    assert_eq!(raised.kwh(), dec!(-100));
    Ok(())
}
```

`P_0` is found the same way as for wind, with `wind::last_unrestricted`.
