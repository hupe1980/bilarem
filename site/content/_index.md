+++
title = "Redispatch 2.0 settlement for Rust and Python"
description = "Compute Redispatch 2.0 lost energy (Ausfallarbeit) under BilAReM, BNetzA BK6-23-241, in Rust, Python or the browser: exact, traceable, ready to reconcile."
template = "index.html"

# The questions on the page and their structured data.
[[extra.faq]]
q = "What is Ausfallarbeit (lost energy)?"
a = "The energy a plant could not feed in, or fed in on top, because of a redispatch measure. It is computed per technical resource and quarter hour: what the plant would have produced, less the limit it was held to, times ¼ h. [Lost energy](@/docs/lost-energy.md)"
[[extra.faq]]
q = "What is BilAReM?"
a = "The Bundesnetzagentur's balancing and lost-energy rules for redispatch (Bilanzierungs- und Ausfallarbeitsregelungen für den Redispatch), decision BK6-23-241 of 7 May 2026. Its chapter 3 on lost energy applies to measures from 1 July 2026 and replaces BK6-20-059. [Regulatory basis](@/docs/regulatory-basis.md)"
[[extra.faq]]
q = "How is the lost energy of a curtailed wind turbine calculated?"
a = "Take the theoretical output from wind speed and the certified power curve, multiply it by the correction factor of the four nearest unrestricted quarter hours, cap it at rated, market-adjusted and available power, subtract the limit, and multiply by ¼ h. [Wind](@/docs/wind.md)"
[[extra.faq]]
q = "Which method applies: exact, simplified or flat-rate?"
a = "For wind and solar the simplified method (vereinfachte Spitzabrechnung), unless the operator elects the exact one (Spitzabrechnung) by 30 November for the next year. Flat-rate (Pauschal-Abrechnung) is open only to plants already settled that way, until the end of 2028, and to plants without quarter-hour metering. Offshore wind can elect Wind-Bin. [Methods](@/docs/methods.md)"
[[extra.faq]]
q = "Who is bilarem for?"
a = "Grid operators settling Redispatch 2.0, plant operators and direct marketers checking what they are paid, and vendors building software for either side."
[[extra.faq]]
q = "Can I use it without writing Rust?"
a = "Yes: from [Python](@/docs/python.md), in the [browser calculator](@/calculator.md), which sends nothing, or with the [command](@/docs/data.md). Each settles and compares."
[[extra.faq]]
q = "How do I find where the other party's numbers differ?"
a = "Pass their quarter-hour values to `compare`. It lists every quarter hour that differs, with the term that decided yours, those only one side has, and whether the 100 kWh clearing threshold of the process documents (a draft) is reached. [Reconciliation](@/docs/reconciliation.md)"
[[extra.faq]]
q = "Does a market adjustment or unavailability reported during a measure count?"
a = "A market adjustment counts from the first quarter hour that begins after it reached the grid operator; before that, the energy stays lost energy. An unavailability always counts, whenever it was reported (BK8-26-001-A 2.5). [Settlement](@/docs/settlement.md)"
[[extra.faq]]
q = "What does the grid operator pay for balancing in the forecast model?"
a = "From 1 January 2027, per quarter hour: the lost energy in MWh times a mixed price of 72.5 % ID-AEP and 27.5 % reBAP, plus 1.35 €/MWh overhead. At negative prices the plant operator pays (BK8-26-001-A). [Balancing](@/docs/balancing.md)"
[[extra.faq]]
q = "How is lost energy rounded?"
a = "BilAReM names no precision. bilarem rounds each quarter hour once, to 3 decimals of kWh, half away from zero, the precision of the market's metering series; the total sums the rounded values."
[[extra.faq]]
q = "What if the text is ambiguous?"
a = "Where BilAReM allows two readings, you choose one; bilarem documents both and every decision it takes. [Readings](@/docs/readings.md)"
[[extra.faq]]
q = "Does it exchange Redispatch 2.0 messages?"
a = "No. bilarem computes. Activation, MSCONS series and the weather models behind the theoretical output belong to the systems around it."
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
