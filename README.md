# bilarem

Redispatch 2.0 settlement for Rust, after BilAReM ("Bilanzieller Ausgleich von
Redispatch-Maßnahmen"), the annex to the Bundesnetzagentur's decision BK6-23-241 of
7 May 2026: the energy a plant lost when it was curtailed (Ausfallarbeit), the planned-value
and forecast models, and the deadlines. Plain functions with no I/O, for grid operators,
direct marketers and plant operators in Germany.

This first release holds one rule, the effective dates of the planned-value model:

```rust
use bilarem::is_planned_value_effective_date;

assert!(is_planned_value_effective_date(10, 1)); // 1 October
```

The lost-energy engine follows in 0.1. The physics it takes as input (a plant's theoretical
output from a power curve or irradiance) is in the `renewables` crate.

Dual-licensed under MIT or Apache-2.0.
