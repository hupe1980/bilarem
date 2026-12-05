+++
title = "Lost energy"
description = "The shape every BilAReM formula shares: direction and sign, the limit P_lim, the minimum of bounds, the quarter-hour factor and the clamp."
weight = 11
[extra]
group = "Concepts"
chapters = "3, 3.1"
+++

Redispatch moves generation to keep the grid within its limits. A grid operator lowers a
plant behind a bottleneck (**negative redispatch**) and raises one on the other side
(**positive redispatch**). The plant operator is compensated for the energy the measure
cost it, and the balance-responsible party's energy account is corrected. Both start from
the same quantity: the **lost energy** `W_A,i` (*Ausfallarbeit*) of each technical
resource in each quarter hour `i`.

## One shape, many formulas

Every formula of chapter 3 has the same shape:

```text
W_A,i = clamp( ( min{ what the plant would have done ; bounds… } − P_lim,i ) × ¼ h )
```

- **What the plant would have done** depends on the plant type and method: the corrected
  theoretical output for wind and solar, the plan for dispatchable plants, the last
  unrestricted quarter hour `P_0` for flat-rate methods.
- **Bounds** are other caps that applied anyway: rated power `P_nenn`, inverter power
  `P_WR`, a market-driven adjustment `P_mbA,i` (the plant would have been reduced for
  market reasons regardless), and available power `P_bean,i` (part of the plant was
  unavailable). The minimum takes the tightest; bilarem names it the **binding** term.
- **`P_lim,i`** is the value the measure held the plant to.
- **`× ¼ h`** turns a quarter-hour mean in kW into kWh.
- **The clamp** is `max{0; …}` for negative redispatch and `min{0; …}` for positive.

All powers are quarter-hour means in kW, ≥ 0.

## Direction and sign

| Direction | What the measure did | Lost energy |
|---|---|---|
| `Direction::Negative` | lowered feed-in (curtailment) | `W_A,i ≥ 0`: energy not produced |
| `Direction::Positive` | raised feed-in | `W_A,i ≤ 0`: extra energy (*Mehrarbeit*) |

Wind and solar plants can only be curtailed, so their formulas clamp at zero from below.
For dispatchable plants both directions occur and the sign carries the meaning.

## The limit P_lim (3.1)

`P_lim,i` depends on who carried out the measure:

```rust
use bilarem::{Direction, limit::Limit};
use rust_decimal_macros::dec;

// Request case (Aufforderungsfall): the operator was asked to stay at or below 500 kW and
// fed in 300 kW. Negative redispatch takes the larger: what the plant did beyond the
// instruction was its own choice.
let request = Limit::Request { actual_kw: dec!(300), instructed_kw: dec!(500) };
assert_eq!(request.value_kw(Direction::Negative), dec!(500));
// Positive redispatch takes the smaller.
assert_eq!(request.value_kw(Direction::Positive), dec!(300));

// Toleration case (Duldungsfall): the grid operator steered the plant; what it fed in counts.
assert_eq!(Limit::Toleration { actual_kw: dec!(420) }.value_kw(Direction::Negative), dec!(420));

// Reference-profile method, and measures fixing a value both ways: the instruction.
assert_eq!(Limit::ReferenceProfile { instructed_kw: dec!(500) }.value_kw(Direction::Negative), dec!(500));
```

Where the actual feed-in of a TR cannot be measured on its own, 3.1 splits the market
location's value onto its TRs; see [Overbuild and split](@/docs/overbuild-and-split.md).

## What "unrestricted" means

Comparison windows, comparison days and `P_0` may only use quarter hours in which the
plant fed in **without restriction** (chapter 1): no redispatch, no other limitation, no
unavailability and no market adjustment. bilarem asks for the restriction, not a flag:

```rust
use bilarem::Restriction;

let r: Option<Restriction> = Some(Restriction::MarketAdjustment);
// None means unrestricted; any variant disqualifies the quarter hour.
assert!(r.is_some());
```

## Rounding

The rules never round. Lost energy is exact to 28 significant digits, and a result carries
the exact value. Round once, at the edge, after the [overbuild cap](@/docs/overbuild-and-split.md):

```rust
use bilarem::round_kwh;
use rust_decimal_macros::dec;

assert_eq!(round_kwh(dec!(166.6665)), dec!(166.667)); // 3 decimals, half away from zero
assert_eq!(round_kwh(dec!(-0.0005)), dec!(-0.001));
```

BilAReM states no precision. The market's metering series (MSCONS) carry at most three
decimals of kWh, so bilarem rounds to that, half away from zero, the commercial rule. The
choice is stated so that both parties can make the same one.
