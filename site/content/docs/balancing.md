+++
title = "Balancing"
description = "BilAReM chapter 2: the planned-value and forecast models, the 2.1.3 financial correction, the forecast-model reimbursement of BK8-26-001-A (mixed price of ID-AEP and reBAP plus 1.35 €/MWh), and moving to the planned-value model."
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
| Settlement | energy balancing, and for fluctuating plants a financial correction (2.1.3) | a reimbursement per MWh of lost energy (BK8-26-001-A) |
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

## The reimbursement in the forecast model (BK8-26-001-A)

In the forecast model the balance-responsible party balances the measure itself. The grid
operator reimburses it, per quarter hour of lost energy, at a **mixed price** of 72.5 %
ID-AEP and 27.5 % reBAP plus an **overhead flat rate** of 1.35 €/MWh (BK8-26-001-A 2.2,
2.3, 2.6). Where no ID-AEP was determined, the ID1 index takes its place (reasons,
Rn. 107).

```text
Aufwendungsersatz_i = W_A,i ÷ 1000 × (0.725 × ID-AEP_i + 0.275 × reBAP_i + 1.35)        (€, kWh, €/MWh)
```

```rust
use bilarem::balancing::{Prices, reimbursement};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let q = "2027-03-01T10:00+01:00".parse()?;
    // 1000 kWh at ID-AEP 80 and reBAP 120 €/MWh: (91 + 1.35) × 1 MWh.
    let prices = Prices { id_aep_eur_mwh: dec!(80), rebap_eur_mwh: dec!(120) };
    assert_eq!(reimbursement(q, dec!(1000), prices)?, dec!(92.35));
    // At negative prices the plant operator pays (2.4).
    let negative = Prices { id_aep_eur_mwh: dec!(-200), rebap_eur_mwh: dec!(-100) };
    assert_eq!(reimbursement(q, dec!(1000), negative)?, dec!(-171.15));
    Ok(())
}
```

Pass the settled lost energy of the quarter hour (`rounded_kwh`). The decision applies
from 01.01.2027 to 31.12.2031; for a quarter hour outside it, `reimbursement` returns
`Error::ReimbursementNotInForce`. Before, BK6 and BK8 Mitteilung Nr. 12 applies; after,
the grid operator balances. The amount is unrounded.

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
