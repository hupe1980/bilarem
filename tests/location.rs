//! Every TR behind one grid location: `settle_location` (003-location-and-clearing).

#![allow(clippy::arithmetic_side_effects, reason = "test arithmetic on small known values")]
#![allow(
    clippy::disallowed_methods,
    reason = "SR-004 measures elapsed time; the library itself never reads the clock"
)]

use std::time::{Duration, Instant};

use bilarem::limit::Limit;
use bilarem::overbuild::{self, Part};
use bilarem::settlement::{Dialect, Issue, IssueKind, Plant, Row, Settlement};
use bilarem::{Direction, Error, Measure, Method, QuarterHour, compare, settle, settle_location};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn qh(s: &str) -> QuarterHour {
    s.parse().unwrap()
}

fn hour(direction: Direction) -> Measure {
    Measure::new(qh("2026-07-14T10:00+02:00").start(), qh("2026-07-14T11:00+02:00").start(), direction)
        .unwrap()
}

/// A flat-rate wind TR curtailed to 0, losing `P_0 / 4` kWh in every quarter hour.
fn tr(measure: &Measure, installed_kw: Decimal, p0_kw: Decimal) -> Settlement {
    let before = measure.start().prev().unwrap();
    let mut rows = vec![Row::new(before).actual(p0_kw)];
    rows.extend(
        measure
            .quarter_hours()
            .map(|q| Row::new(q).limit(Limit::Request { actual_kw: dec!(0), instructed_kw: dec!(0) })),
    );
    settle(measure, &Plant::wind_onshore(installed_kw), Method::FlatRate, &rows).unwrap()
}

fn fed(measure: &Measure, kwh: Decimal) -> Vec<(QuarterHour, Decimal)> {
    measure.quarter_hours().map(|q| (q, kwh)).collect()
}

/// 003-location-and-clearing/SR-003: the cut is `overbuild::cap` on exact values.
#[test]
fn sr_003_us1_the_excess_is_cut_pro_rata_to_installed_capacity() {
    let m = hour(Direction::Negative);
    let a = tr(&m, dec!(3000), dec!(40)); // 10 kWh per quarter hour
    let b = tr(&m, dec!(1000), dec!(800)); // 200 kWh per quarter hour
    let farm = settle_location(&[a.clone(), b.clone()], dec!(400), &fed(&m, dec!(0))).unwrap();

    for q in farm.quarters() {
        assert_eq!((q.cap_kwh, q.before_kwh, q.cut_kwh), (dec!(100), dec!(210), dec!(110)));
    }
    let [ca, cb] = farm.trs() else { panic!("two TRs") };
    for (qa, qb) in ca.quarters().iter().zip(cb.quarters()) {
        let parts = [
            Part { lost_kwh: qa.result.kwh(), installed_kw: dec!(3000) },
            Part { lost_kwh: qb.result.kwh(), installed_kw: dec!(1000) },
        ];
        let by_hand = overbuild::cap(&parts, dec!(400), dec!(0)).unwrap();
        assert_eq!(vec![qa.kwh(), qb.kwh()], by_hand.parts);
        assert_eq!((qa.kwh(), qb.kwh()), (dec!(0), dec!(100)));
        assert_eq!((qa.cut_kwh, qb.cut_kwh), (dec!(10), dec!(100)));
        // The rule's own result is untouched.
        assert_eq!((qa.result.kwh(), qb.result.kwh()), (dec!(10), dec!(200)));
    }
    assert_eq!((ca.total_kwh(), cb.total_kwh(), farm.total_kwh()), (dec!(0), dec!(400), dec!(400)));
    assert_eq!((a.total_kwh(), b.total_kwh()), (dec!(40), dec!(800)), "the inputs are not changed");
    assert_eq!(ca.connection_kw(), Some(dec!(400)));
}

#[test]
fn us1_within_the_cap_nothing_changes_but_the_stamp() {
    let m = hour(Direction::Negative);
    let a = tr(&m, dec!(3000), dec!(40));
    let b = tr(&m, dec!(1000), dec!(800));
    let farm = settle_location(&[a.clone(), b.clone()], dec!(4000), &fed(&m, dec!(100))).unwrap();
    for (capped, original) in farm.trs().iter().zip([&a, &b]) {
        assert_eq!(capped.total_kwh(), original.total_kwh());
        assert!(capped.quarters().iter().all(|q| q.cut_kwh.is_zero()));
        assert_eq!(capped.quarters().len(), original.quarters().len());
    }
    assert!(farm.quarters().iter().all(|q| q.cut_kwh.is_zero() && q.cap_kwh == dec!(900)));
    assert_eq!(farm.total_kwh(), dec!(840));
}

#[test]
fn us1_feed_in_above_the_connection_cuts_everything() {
    let m = hour(Direction::Negative);
    let farm = settle_location(
        &[tr(&m, dec!(3000), dec!(40)), tr(&m, dec!(1000), dec!(800))],
        dec!(400),
        &fed(&m, dec!(500)),
    )
    .unwrap();
    assert!(farm.quarters().iter().all(|q| q.cap_kwh.is_zero()));
    assert_eq!(farm.total_kwh(), dec!(0));
}

#[test]
fn us1_a_positive_measure_is_not_cut() {
    let m = hour(Direction::Positive);
    let before = m.start().prev().unwrap();
    let mut rows = vec![Row::new(before).actual(dec!(500))];
    rows.extend(
        m.quarter_hours().map(|q| Row::new(q).limit(Limit::ReferenceProfile { instructed_kw: dec!(900) })),
    );
    let s = settle(&m, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows).unwrap();
    assert_eq!(s.total_kwh(), dec!(-400));
    let farm = settle_location(&[s], dec!(0), &fed(&m, dec!(0))).unwrap();
    assert_eq!(farm.total_kwh(), dec!(-400));
}

/// 003-location-and-clearing/SR-005: the cut is visible in the trace and the CSV.
#[test]
fn sr_005_us1_the_cut_shows_in_trace_and_csv() {
    let m = hour(Direction::Negative);
    let farm = settle_location(
        &[tr(&m, dec!(3000), dec!(40)), tr(&m, dec!(1000), dec!(800))],
        dec!(400),
        &fed(&m, dec!(0)),
    )
    .unwrap();
    let b = farm.trs().get(1).unwrap();
    let text = b.to_string();
    assert!(
        text.contains("Grid location: connection 400 kW; the cut per quarter hour is BilAReM 3.4"),
        "{text}"
    );
    assert!(text.contains("Cut kWh"), "{text}");
    assert!(
        text.contains(
            "2026-07-14 10:00+02:00  P_0                  800             0       100.000       100.000"
        ),
        "{text}"
    );

    for (dialect, sep) in [(Dialect::English, ','), (Dialect::German, ';')] {
        let csv = b.to_csv(dialect);
        for (line, q) in csv.split("\r\n").skip(1).filter(|l| !l.is_empty()).zip(b.quarters()) {
            let fields: Vec<&str> = line.split(sep).collect();
            assert_eq!(fields.len(), 6, "{line}");
            let parse = |i: usize| fields.get(i).unwrap().replace(',', ".").parse::<Decimal>().unwrap();
            assert_eq!((parse(4), parse(5)), (q.cut_kwh, q.rounded_kwh()), "{line}");
        }
    }

    let uncapped = tr(&m, dec!(1000), dec!(800)).to_string();
    assert!(!uncapped.contains("Cut kWh") && !uncapped.contains("Grid location"), "{uncapped}");

    assert_eq!(
        farm.to_string(),
        "Lost energy of 2 TRs behind one grid location, connection 400 kW (BilAReM 3.4)\n\
         Measure: 2026-07-14 10:00+02:00 to 2026-07-14 11:00+02:00, negative redispatch, 4 quarter hours\n\
         TR 1: onshore wind, 3000 kW installed, flat-rate method (Pauschal-Abrechnung): 40.000 kWh before the cut, 0.000 kWh after\n\
         TR 2: onshore wind, 1000 kW installed, flat-rate method (Pauschal-Abrechnung): 800.000 kWh before the cut, 400.000 kWh after\n\
         \n\
         Quarter hour              Fed in kWh       Cap kWh    Before kWh       Cut kWh\n\
         2026-07-14 10:00+02:00         0.000       100.000       210.000       110.000\n\
         2026-07-14 10:15+02:00         0.000       100.000       210.000       110.000\n\
         2026-07-14 10:30+02:00         0.000       100.000       210.000       110.000\n\
         2026-07-14 10:45+02:00         0.000       100.000       210.000       110.000\n\
         Total after the cut: 400.000 kWh"
    );
}

#[test]
fn us1_compare_uses_the_capped_values() {
    let m = hour(Direction::Negative);
    let b = tr(&m, dec!(1000), dec!(800));
    let farm =
        settle_location(&[tr(&m, dec!(3000), dec!(40)), b.clone()], dec!(400), &fed(&m, dec!(0))).unwrap();
    let capped = farm.trs().get(1).unwrap();
    let theirs_capped: Vec<_> = capped.quarters().iter().map(|q| (q.quarter, q.kwh())).collect();
    assert!(compare(capped, &theirs_capped).unwrap().agrees());
    let theirs_uncapped: Vec<_> = b.quarters().iter().map(|q| (q.quarter, q.kwh())).collect();
    let c = compare(capped, &theirs_uncapped).unwrap();
    assert_eq!(c.total_difference_kwh, dec!(400));
    assert!(c.clearing_threshold_reached());
}

/// 003-location-and-clearing/SR-001: settlements that are not one location are refused.
#[test]
fn sr_001_us2_not_one_location_is_refused() {
    let m = hour(Direction::Negative);
    let a = tr(&m, dec!(3000), dec!(40));
    let shorter =
        Measure::new(m.start().start(), qh("2026-07-14T10:30+02:00").start(), Direction::Negative).unwrap();
    let other = tr(&shorter, dec!(1000), dec!(800));
    let err = settle_location(&[a.clone(), other], dec!(400), &fed(&m, dec!(0))).unwrap_err();
    assert!(matches!(err, Error::NotOneLocation { index: 1, .. }), "{err}");
    assert!(err.to_string().contains("settlement 1 cannot be capped"), "{err}");
    assert!(err.to_string().contains("BilAReM 3.4"), "{err}");

    let capped = settle_location(std::slice::from_ref(&a), dec!(400), &fed(&m, dec!(0))).unwrap();
    let again = capped.trs().first().unwrap().clone();
    let err = settle_location(&[a, again], dec!(400), &fed(&m, dec!(0))).unwrap_err();
    assert!(
        matches!(err, Error::NotOneLocation { index: 1, reason } if reason.contains("already capped")),
        "{err}"
    );

    let err = settle_location(&[], dec!(400), &[]).unwrap_err();
    assert!(matches!(err, Error::NotOneLocation { index: 0, .. }), "{err}");
}

#[test]
fn sr_001_a_different_direction_is_another_measure() {
    let neg = tr(&hour(Direction::Negative), dec!(3000), dec!(40));
    let pos = Measure::new(neg.measure().start().start(), neg.measure().end(), Direction::Positive).unwrap();
    let before = pos.start().prev().unwrap();
    let mut rows = vec![Row::new(before).actual(dec!(500))];
    rows.extend(
        pos.quarter_hours().map(|q| Row::new(q).limit(Limit::ReferenceProfile { instructed_kw: dec!(900) })),
    );
    let p = settle(&pos, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows).unwrap();
    let err = settle_location(&[neg, p], dec!(400), &fed(&pos, dec!(0))).unwrap_err();
    assert!(matches!(err, Error::NotOneLocation { index: 1, .. }), "{err}");
}

/// 003-location-and-clearing/SR-002: every feed-in gap and duplicate at once.
#[test]
fn sr_002_us2_feed_in_gaps_and_duplicates_are_all_reported() {
    let m = hour(Direction::Negative);
    let qs: Vec<QuarterHour> = m.quarter_hours().collect();
    let [q0, q1, q2, q3] = qs.as_slice() else { panic!("four quarter hours") };
    let outside = qh("2026-07-14T12:00+02:00");
    let fed_in = [(*q0, dec!(1)), (*q0, dec!(2)), (*q3, dec!(0)), (outside, dec!(5)), (outside, dec!(6))];
    let err = settle_location(&[tr(&m, dec!(3000), dec!(40))], dec!(400), &fed_in).unwrap_err();
    let Error::Rows { issues } = &err else { panic!("{err}") };
    assert_eq!(
        issues,
        &[
            Issue { quarter: *q0, kind: IssueKind::Duplicate },
            Issue { quarter: *q1, kind: IssueKind::MissingValue("fed_in_kwh") },
            Issue { quarter: *q2, kind: IssueKind::MissingValue("fed_in_kwh") },
        ]
    );
}

#[test]
fn a_negative_connection_is_refused() {
    let m = hour(Direction::Negative);
    let err = settle_location(&[tr(&m, dec!(3000), dec!(40))], dec!(-1), &fed(&m, dec!(0))).unwrap_err();
    assert!(matches!(err, Error::Negative { field: "connection_kw", .. }), "{err}");
}

/// 003-location-and-clearing/SR-004 and SC-004: 50 TRs for a day, under 50 ms optimised
/// (`cargo test --release`), under a second in a test build.
#[test]
fn sr_004_fifty_trs_for_a_day() {
    let m = Measure::new(
        qh("2026-07-14T00:00+02:00").start(),
        qh("2026-07-15T00:00+02:00").start(),
        Direction::Negative,
    )
    .unwrap();
    let trs: Vec<Settlement> =
        (1..=50).map(|i| tr(&m, Decimal::from(i * 100), Decimal::from(i * 90))).collect();
    let t = Instant::now();
    let farm = settle_location(&trs, dec!(30000), &fed(&m, dec!(1000))).unwrap();
    let budget = if cfg!(debug_assertions) { Duration::from_secs(1) } else { Duration::from_millis(50) };
    assert!(t.elapsed() < budget, "{:?}", t.elapsed());
    assert_eq!(farm.quarters().len(), 96);
    for q in farm.quarters() {
        assert!(q.before_kwh - q.cut_kwh <= q.cap_kwh.max(Decimal::ZERO) || q.cut_kwh.is_zero());
    }
}
