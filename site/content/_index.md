+++
title = "Redispatch 2.0 settlement for Rust and Python"
description = "Settle Redispatch 2.0 lost energy (Ausfallarbeit) under BilAReM (BNetzA BK6-23-241) in one call: wind, Wind-Bin, solar and dispatchable plants, a trace and CSV to send, reconciliation with the other party."
template = "index.html"
+++

```rust
use bilarem::limit::Limit;
use bilarem::settlement::{Plant, Row};
use bilarem::{Direction, Measure, Method, QuarterHour, Restriction, settle};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Curtailed to 600 kW from 10:00 to 11:00 (Berlin).
    let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T11:00+02:00".parse()?, Direction::Negative)?;

    // The hour before: 900 kW measured against 1000 kW theoretical.
    let hour_before: QuarterHour = "2026-07-14T09:00+02:00".parse()?;
    let mut rows: Vec<Row> = std::iter::successors(Some(hour_before), |q| q.next())
        .take(4)
        .map(|q| Row::new(q).actual(dec!(900)).theoretical(dec!(1000)))
        .collect();
    // Inside the measure: the theoretical output and the limit.
    let held = Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) };
    for (q, theoretical) in measure.quarter_hours().zip([dec!(2000), dec!(2100), dec!(3500), dec!(1000)]) {
        rows.push(Row::new(q).actual(dec!(600)).restricted(Restriction::Redispatch).theoretical(theoretical).limit(held));
    }

    let settlement = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows)?;
    assert_eq!(settlement.total_kwh(), dec!(1297.5));
    println!("{settlement}");
    Ok(())
}
```

```text
Lost energy of one onshore wind TR, simplified method (vereinfachte Spitzabrechnung) (BilAReM 3.2.2.2)
Measure: 2026-07-14 10:00+02:00 to 2026-07-14 11:00+02:00, negative redispatch, 4 quarter hours
Basis: comparison window before the measure, 2026-07-14 09:00+02:00 to 2026-07-14 10:00+02:00: P_VZ,ist 900 kW / P_VZ,theo 1000 kW, KF 0.9
Rule set: BilAReM 2026 (BK6-23-241, 07.05.2026)

Quarter hour            Binding               kW      P_lim kW           kWh
2026-07-14 10:00+02:00  KF·P_theo           1800           600       300.000
2026-07-14 10:15+02:00  KF·P_theo           1890           600       322.500
2026-07-14 10:30+02:00  P_nenn              3000           600       600.000
2026-07-14 10:45+02:00  KF·P_theo            900           600        75.000
Total                                                               1297.500
```
