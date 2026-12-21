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

/// Every row from 10:00 (ramp) to 10:45 carries a market adjustment of 1000 kW reported
/// at `reported`.
fn with_market(reported: &str) -> Vec<Row> {
    rows()
        .into_iter()
        .map(|row| if row.limit.is_some() { row.market(dec!(1000), at(reported)) } else { row })
        .collect()
}

/// 011-bk8-final-text/SR-001: a market adjustment counts in the quarter hours that begin
/// after it was reported (BK8-26-001-A 2.5 S. 2; Rn. 116, 119), not from the measure's start.
#[test]
fn sr_001_a_market_adjustment_counts_per_quarter_hour() {
    let m = instructed().with_ramps(1, 0).unwrap();
    let plant = Plant::wind_onshore(dec!(3000));
    let kwh = |s: &bilarem::Settlement| s.quarters().iter().map(|q| q.kwh()).collect::<Vec<_>>();

    // Reported 10:30 sharp: not "vor Beginn" of 10:30, so it counts from 10:45 only.
    // Not applied: (1800 − 1500) / 4 = 75 and (1800 − 600) / 4 = 300; applied: (1000 − 600) / 4.
    let s = settle(&m, &plant, Method::Simplified, &with_market("2026-07-14T10:30+02:00")).unwrap();
    assert_eq!(kwh(&s), [dec!(75), dec!(300), dec!(300), dec!(100)]);
    let late = |q: &str| Ignored {
        quarter: qh(q),
        value: Reported { kw: dec!(1000), reported_at: at("2026-07-14T10:30+02:00") },
    };
    assert_eq!(
        s.ignored(),
        [late("2026-07-14T10:00+02:00"), late("2026-07-14T10:15+02:00"), late("2026-07-14T10:30+02:00")]
    );
    let text = s.to_string();
    assert!(
        text.contains(
            "Not applied, reported after the quarter hour began: P_mbA 1000 kW in 2026-07-14 10:30+02:00, reported 2026-07-14 10:30:00+02:00"
        ),
        "{text}"
    );

    // One second earlier it counts from 10:30.
    let s = settle(&m, &plant, Method::Simplified, &with_market("2026-07-14T10:29:59+02:00")).unwrap();
    assert_eq!(kwh(&s), [dec!(75), dec!(300), dec!(100), dec!(100)]);
    assert_eq!(s.ignored().len(), 2);

    // Before the measure, ramp included: everywhere; min(1800, 1000) − 1500 clamps to 0.
    let s = settle(&m, &plant, Method::Simplified, &with_market("2026-07-14T09:59+02:00")).unwrap();
    assert_eq!(kwh(&s), [dec!(0), dec!(100), dec!(100), dec!(100)]);
    assert!(s.ignored().is_empty());
}

/// 011-bk8-final-text/SR-002: an unavailability counts "unabhängig davon, ob oder wann
/// eine Meldung vorlag" (BK8-26-001-A 2.5 S. 1; Rn. 117).
#[test]
fn sr_002_an_unavailability_always_counts() {
    let rows: Vec<Row> = rows().into_iter().map(|r| r.available(dec!(1000))).collect();
    let wind = settle(&instructed(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    // (min(1800, 1000) − 600) / 4 in each of the three quarter hours.
    assert_eq!(wind.total_kwh(), dec!(300));
    assert!(wind.ignored().is_empty());

    let m = Measure::new(at("2026-07-14T10:00+02:00"), at("2026-07-14T10:15+02:00"), Direction::Negative)
        .unwrap();
    let rows = [
        Row::new(qh("2026-07-14T09:45+02:00")).actual(dec!(1200)),
        Row::new(qh("2026-07-14T10:00+02:00"))
            .available(dec!(800))
            .limit(Limit::ReferenceProfile { instructed_kw: dec!(400) }),
    ];
    let s = settle(&m, &Plant::non_fluctuating(dec!(1500)), Method::FlatRate, &rows).unwrap();
    assert_eq!(s.total_kwh(), dec!(100)); // (min(1200, 800) − 400) / 4
}

#[test]
fn values_a_rule_does_not_read_are_not_listed() {
    // Non-fluctuating exact reads neither P_mbA nor P_bean.
    let m = Measure::new(at("2026-07-14T10:00+02:00"), at("2026-07-14T10:15+02:00"), Direction::Negative)
        .unwrap();
    let rows = [Row::new(qh("2026-07-14T10:00+02:00"))
        .planned(dec!(1000))
        .market(dec!(1), at("2026-07-14T11:00+02:00"))
        .available(dec!(1))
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
            "irradiance_kw_m2":null,"planned_kw":null,"limit":null,"wind_bin_factor":null,"available_kw":null,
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
