+++
title = "Balancing"
description = "The planned-value and forecast models of BilAReM chapter 2: the 2.1.3 financial correction, effective dates and the assignment notice for migrating to the planned-value model."
weight = 30
[extra]
group = "Process"
chapters = "2, 2.1.3, 2.2, 2.3"
+++

A redispatch measure changes what a plant feeds in, and so the energy account of its
balance-responsible party. Chapter 2 says who corrects that account, and how. Every
controllable resource (SR) is in exactly one of two **balancing models**.

## The two models

| | Planned-value model (`PlannedValue`) | Forecast model (`Forecast`) |
|---|---|---|
| Who balances | the grid operator, through a redispatch balancing group | nobody: the deviation lands in the plant's balancing group |
| Settlement | energy balancing, and for fluctuating plants a financial correction (2.1.3) | financial compensation only |
| Future | the target for SRs relevant to the transmission grid by **1 January 2031** | grid-operator balancing waived until **31 December 2031** |

## The financial correction (2.1.3)

For fluctuating plants in the planned-value model, the energy the grid operator balanced
and the lost energy settled afterwards can differ. The difference is settled financially
per quarter hour at the intraday price (ID-AEP, or ID1 where no ID-AEP is published):

```text
Korr_fin,i = (W_A,i − W_Ausgl,i) ÷ 1000 × ID-AEP_i        (€, kWh, €/MWh)
```

```rust
use bilarem::balancing::financial_correction;
use rust_decimal_macros::dec;

fn main() -> Result<(), bilarem::Error> {
    // 1200 kWh lost, 1000 kWh balanced, at 80 €/MWh: 16 € more for the operator.
    assert_eq!(financial_correction(dec!(1200), dec!(1000), dec!(80))?, dec!(16));
    // The sign is kept: balanced too much, or a negative price.
    assert_eq!(financial_correction(dec!(800), dec!(1000), dec!(80))?, dec!(-16));
    Ok(())
}
```

The amount is unrounded; rounding to cents is the invoice's.

## Moving to the planned-value model (2.3.2)

A move takes effect only at the start of a quarter, and must be announced at least six
months ahead. It goes one way: there is no return to the forecast model.

```rust
use bilarem::{Error, balancing::{AssignmentNotice, BalancingModel}};
use jiff::civil::date;

fn main() {
    let notice = AssignmentNotice {
        current: BalancingModel::Forecast,
        given_on: date(2026, 8, 15),
        effective_on: date(2027, 1, 1),
    };
    // Six months from 15 August is 15 February: the earliest quarter start is 1 April.
    assert!(matches!(notice.validate(), Err(Error::NoticeTooShort { earliest, .. }) if earliest == date(2027, 4, 1)));
}
```

`balancing::is_effective_date` and `next_effective_date` give the quarter starts. For a
new SR, the notice deadline depends on when the grid operator was informed; see
[Deadlines](@/docs/deadlines.md).
