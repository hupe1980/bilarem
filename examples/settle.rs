//! Settle a curtailed wind turbine for one hour, print the trace, compare it with the
//! plant operator's numbers, then cap it together with a second turbine behind one grid
//! connection: `cargo run --example settle`.

use bilarem::limit::Limit;
use bilarem::settlement::{Dialect, Plant, Row};
use bilarem::{Direction, Measure, Method, QuarterHour, Restriction, compare, settle, settle_location};
use rust_decimal_macros::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let measure = Measure::new(
        "2026-07-14T10:00+02:00".parse()?,
        "2026-07-14T11:00+02:00".parse()?,
        Direction::Negative,
    )?;
    let hour_before: QuarterHour = "2026-07-14T09:00+02:00".parse()?;

    // The hour before ran at 90 % of theory; inside, the turbine was held at 600 kW.
    let mut rows: Vec<Row> = std::iter::successors(Some(hour_before), |q| q.next())
        .take(4)
        .map(|q| Row::new(q).actual(dec!(900)).theoretical(dec!(1000)))
        .collect();
    for (q, theoretical) in measure.quarter_hours().zip([dec!(2000), dec!(2100), dec!(3500), dec!(1000)]) {
        rows.push(
            Row::new(q)
                .actual(dec!(600))
                .restricted(Restriction::Redispatch)
                .theoretical(theoretical)
                .limit(Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) }),
        );
    }

    let ours = settle(&measure, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows)?;
    println!("{ours}\n");
    println!("{}", ours.to_csv(Dialect::German));

    // The plant operator sent three of the four quarter hours.
    let theirs: Vec<_> = ours.quarters().iter().take(3).map(|q| (q.quarter, q.kwh())).collect();
    println!("{}\n", compare(&ours, &theirs)?);

    // A second, flat-rate turbine shares a 3 MW connection; the first still feeds 600 kW.
    let mut flat = vec![Row::new(hour_before).actual(dec!(1500))];
    flat.extend(
        measure
            .quarter_hours()
            .map(|q| Row::new(q).limit(Limit::Request { actual_kw: dec!(0), instructed_kw: dec!(0) })),
    );
    let neighbour = settle(&measure, &Plant::wind_onshore(dec!(2000)), Method::FlatRate, &flat)?;
    let fed_in: Vec<_> = measure.quarter_hours().map(|q| (q, dec!(150))).collect();
    let farm = settle_location(&[ours, neighbour], dec!(3000), &fed_in)?;
    println!("{farm}");
    Ok(())
}
