//! Ramp quarter hours and report times (004-ramps-and-reports).

#![allow(clippy::arithmetic_side_effects, reason = "test arithmetic on small known values")]

use bilarem::limit::Limit;
use bilarem::settlement::{Ignored, Plant, Reported, Row};
use bilarem::{Direction, Measure, Method, QuarterHour, Restriction, settle};
use jiff::Timestamp;
use rust_decimal_macros::dec;

fn qh(s: &str) -> QuarterHour {
    s.parse().unwrap()
}

fn at(s: &str) -> Timestamp {
    s.parse().unwrap()
}

/// Instructed 10:15–11:00, Berlin.
fn instructed() -> Measure {
    Measure::new(at("2026-07-14T10:15+02:00"), at("2026-07-14T11:00+02:00"), Direction::Negative).unwrap()
}

/// A window of 90 % at 09:00–09:45, then rows from 10:00 to 11:00 held at 600 kW with
/// `P_theo` 2000 kW; 10:00 and 11:00 are the ramps, tolerated at 1500 and 1200 kW.
fn rows() -> Vec<Row> {
    let first = qh("2026-07-14T09:00+02:00");
    let all: Vec<QuarterHour> = std::iter::successors(Some(first), |q| q.next()).take(9).collect();
    let mut rows: Vec<Row> =
        all[..4].iter().map(|&q| Row::new(q).actual(dec!(900)).theoretical(dec!(1000))).collect();
    for (i, &q) in all[4..].iter().enumerate() {
        let limit = match i {
            0 => Limit::Toleration { actual_kw: dec!(1500) },
            4 => Limit::Toleration { actual_kw: dec!(1200) },
            _ => Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) },
        };
        rows.push(Row::new(q).restricted(Restriction::Redispatch).theoretical(dec!(2000)).limit(limit));
    }
    rows
}

#[test]
fn ramps_extend_the_measure() {
    let m = instructed().with_ramps(1, 1).unwrap();
    assert_eq!((m.len(), m.ramps()), (5, (1, 1)));
    assert_eq!(m.start(), qh("2026-07-14T10:00+02:00"));
    assert_eq!(m.instructed_start(), qh("2026-07-14T10:15+02:00"));
    assert_eq!(m.last_quarter_hour(), qh("2026-07-14T11:00+02:00"));
    assert_eq!(m.with_ramps(0, 0).unwrap(), instructed(), "with_ramps replaces");
    assert_eq!(instructed().ramps(), (0, 0));
}

/// 004-ramps-and-reports/SR-001: ramp quarter hours are settled with the instruction.
#[test]
fn sr_001_ramp_quarter_hours_are_lost_energy() {
    let without =
        settle(&instructed(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows()).unwrap();
    let with = settle(
        &instructed().with_ramps(1, 1).unwrap(),
        &Plant::wind_onshore(dec!(3000)),
        Method::Simplified,
        &rows(),
    )
    .unwrap();
    assert_eq!(without.total_kwh(), dec!(900)); // 3 × (1800 − 600) / 4
    // + (1800 − 1500) / 4 before and (1800 − 1200) / 4 after
    assert_eq!(with.total_kwh(), dec!(900) + dec!(75) + dec!(150));
    assert_eq!(with.quarters().len(), 5);
    assert!(with.to_string().contains(
        "Measure: 2026-07-14 10:00+02:00 to 2026-07-14 11:15+02:00, negative redispatch, 5 quarter hours incl. ramps: 1 before, 1 after"
    ));
}

#[test]
fn a_ramp_the_plant_would_have_run_anyway_gives_nothing() {
    let mut rows = rows();
    // At 11:00 the wind dropped: corrected theory 900 kW is below the 1200 kW tolerated.
    let last = rows.last_mut().unwrap();
    last.theoretical_kw = Some(dec!(1000));
    let s = settle(
        &instructed().with_ramps(1, 1).unwrap(),
        &Plant::wind_onshore(dec!(3000)),
        Method::Simplified,
        &rows,
    )
    .unwrap();
    let ramp = s.quarters().last().unwrap();
    assert_eq!(ramp.kwh(), dec!(0));
    assert!(ramp.result.clamped());
}

/// 004-ramps-and-reports/SR-002: a market adjustment or unavailability reported at or
/// after the instructed start is not applied and is listed.
#[test]
fn sr_002_late_reports_are_not_applied() {
    let m = instructed().with_ramps(1, 0).unwrap();
    let mut rows = rows();
    // 10:00 (ramp): reported 10:05, before the instructed start → applies.
    // 10:15: reported 10:15 sharp → late. 10:30: reported 10:14 → applies.
    for row in &mut rows {
        match row.quarter.to_string().as_str() {
            "2026-07-14 10:00+02:00" => *row = row.market(dec!(1000), at("2026-07-14T10:05+02:00")),
            "2026-07-14 10:15+02:00" => *row = row.market(dec!(1000), at("2026-07-14T10:15+02:00")),
            "2026-07-14 10:30+02:00" => *row = row.available(dec!(1000), at("2026-07-14T10:14:59+02:00")),
            _ => {}
        }
    }
    let s = settle(&m, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    let kwh: Vec<_> = s.quarters().iter().map(|q| q.kwh()).collect();
    // ramp: min(1800, 1000) − 1500 → 0; late market ignored: 300; available 1000: 100; 300.
    assert_eq!(kwh, [dec!(0), dec!(300), dec!(100), dec!(300)]);
    assert_eq!(
        s.ignored(),
        [Ignored {
            quarter: qh("2026-07-14T10:15+02:00"),
            field: "market",
            value: Reported { kw: dec!(1000), reported_at: at("2026-07-14T10:15+02:00") },
        }]
    );
    let text = s.to_string();
    assert!(
        text.contains(
            "Not applied, reported after the measure began: P_mbA 1000 kW in 2026-07-14 10:15+02:00, reported 2026-07-14 10:15:00+02:00"
        ),
        "{text}"
    );
}

#[test]
fn late_availability_of_a_dispatchable_plant_is_not_applied() {
    let m = Measure::new(at("2026-07-14T10:00+02:00"), at("2026-07-14T10:15+02:00"), Direction::Negative)
        .unwrap();
    let rows = |reported| {
        [
            Row::new(qh("2026-07-14T09:45+02:00")).actual(dec!(1200)),
            Row::new(qh("2026-07-14T10:00+02:00"))
                .available(dec!(800), at(reported))
                .limit(Limit::ReferenceProfile { instructed_kw: dec!(400) }),
        ]
    };
    let plant = Plant::non_fluctuating(dec!(1500));
    let timely = settle(&m, &plant, Method::FlatRate, &rows("2026-07-14T09:00+02:00")).unwrap();
    let late = settle(&m, &plant, Method::FlatRate, &rows("2026-07-14T10:01+02:00")).unwrap();
    assert_eq!((timely.total_kwh(), late.total_kwh()), (dec!(100), dec!(200)));
    assert_eq!((timely.ignored().len(), late.ignored().len()), (0, 1));
}

#[test]
fn values_a_rule_does_not_read_are_not_listed() {
    // Non-fluctuating exact reads neither P_mbA nor P_bean.
    let m = Measure::new(at("2026-07-14T10:00+02:00"), at("2026-07-14T10:15+02:00"), Direction::Negative)
        .unwrap();
    let rows = [Row::new(qh("2026-07-14T10:00+02:00"))
        .planned(dec!(1000))
        .market(dec!(1), at("2026-07-14T11:00+02:00"))
        .available(dec!(1), at("2026-07-14T11:00+02:00"))
        .limit(Limit::ReferenceProfile { instructed_kw: dec!(400) })];
    let s = settle(&m, &Plant::non_fluctuating(dec!(1500)), Method::Exact, &rows).unwrap();
    assert!(s.ignored().is_empty());
    assert_eq!(s.total_kwh(), dec!(150));
}

#[cfg(feature = "serde")]
#[test]
fn ramps_and_report_times_round_trip_through_json() {
    let m = instructed().with_ramps(2, 1).unwrap();
    let json = serde_json::to_string(&m).unwrap();
    assert!(json.contains("\"ramp_before\":2") && json.contains("\"ramp_after\":1"), "{json}");
    assert_eq!(serde_json::from_str::<Measure>(&json).unwrap(), m);
    assert!(!serde_json::to_string(&instructed()).unwrap().contains("ramp"));

    let row: Row = serde_json::from_str(
        r#"{"quarter":"2026-07-14T08:15:00Z","actual_kw":null,"restriction":null,"theoretical_kw":null,
            "irradiance_kw_m2":null,"planned_kw":null,"limit":null,"wind_bin_factor":null,"available":null,
            "market":{"kw":"400","reported_at":"2026-07-14T08:05:00Z"}}"#,
    )
    .unwrap();
    assert_eq!(row.market, Some(Reported { kw: dec!(400), reported_at: at("2026-07-14T08:05:00Z") }));
}

/// 004-ramps-and-reports/SR-003: ramps past the representable range are an error.
#[test]
fn sr_003_ramps_past_the_range_are_an_error() {
    let m = Measure::new(at("9999-12-30T00:00Z"), at("9999-12-30T00:15Z"), Direction::Negative).unwrap();
    assert!(matches!(m.with_ramps(0, 1_000_000), Err(bilarem::Error::TimeOutOfRange)));
    let m =
        Measure::new(at("-009999-01-03T00:00Z"), at("-009999-01-03T00:15Z"), Direction::Negative).unwrap();
    assert!(matches!(m.with_ramps(1_000_000, 0), Err(bilarem::Error::TimeOutOfRange)));
}

/// 006-instructions-and-inputs/SR-001: every quarter hour in which the instruction is
/// valid, fully or partly, counts whole (the decision's reasons, p. 26).
#[test]
fn an_instruction_covers_whole_quarter_hours() {
    let covering = |a: &str, b: &str| Measure::covering(at(a), at(b), Direction::Negative);
    assert_eq!(covering("2026-07-14T10:15+02:00", "2026-07-14T11:00+02:00").unwrap(), instructed());
    assert_eq!(covering("2026-07-14T10:29:59+02:00", "2026-07-14T10:30:01+02:00").unwrap().len(), 2);
    assert_eq!(covering("2026-07-14T10:20+02:00", "2026-07-14T10:21+02:00").unwrap().len(), 1);
    assert!(matches!(
        covering("2026-07-14T10:20+02:00", "2026-07-14T10:20+02:00"),
        Err(bilarem::Error::EmptyMeasure { .. })
    ));
}
