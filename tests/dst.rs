//! Daylight-saving days: 92 quarter hours on 29.03.2026, 100 on 25.10.2026. Days and
//! months are Berlin's; the plant factor stays on UTC+1 all year.

use bilarem::{Direction, Measure, QuarterHour, solar};
use jiff::Timestamp;
use jiff::civil::date;
use rust_decimal_macros::dec;

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

#[test]
fn the_spring_day_has_92_quarter_hours() {
    let m = Measure::new(ts("2026-03-28T23:00Z"), ts("2026-03-29T22:00Z"), Direction::Negative).unwrap();
    assert_eq!(m.len(), 92);
    assert!(m.quarter_hours().all(|q| q.berlin_date() == date(2026, 3, 29)));
}

#[test]
fn the_autumn_day_has_100_quarter_hours() {
    let m = Measure::new(ts("2026-10-24T22:00Z"), ts("2026-10-25T23:00Z"), Direction::Negative).unwrap();
    assert_eq!(m.len(), 100);
    assert!(m.quarter_hours().all(|q| q.berlin_date() == date(2026, 10, 25)));
}

#[test]
fn the_repeated_hour_is_two_distinct_quarter_hours() {
    let a: QuarterHour = "2026-10-25T00:30Z".parse().unwrap();
    let b: QuarterHour = "2026-10-25T01:30Z".parse().unwrap();
    assert_eq!(a.berlin_datetime(), b.berlin_datetime());
    assert_ne!(a, b);
    assert_eq!(a.to_string(), "2026-10-25 02:30+02:00");
    assert_eq!(b.to_string(), "2026-10-25 02:30+01:00");
}

#[test]
fn the_plant_factor_ignores_summer_time() {
    // 06:00 UTC+1 is 05:00 UTC in winter and in summer alike.
    for day in ["2026-03-28", "2026-03-29", "2026-10-25", "2026-10-26"] {
        let q: QuarterHour = format!("{day}T04:45Z").parse().unwrap();
        assert_eq!(solar::plant_factor(q), dec!(0), "{day}");
        let q: QuarterHour = format!("{day}T05:00Z").parse().unwrap();
        assert!(solar::plant_factor(q) > dec!(0), "{day}");
    }
}

#[test]
fn utc_plus_one_is_fixed() {
    let q: QuarterHour = "2026-07-01T10:00Z".parse().unwrap();
    assert_eq!(q.utc_plus_one().hour(), 11);
    assert_eq!(q.berlin_datetime().hour(), 12);
}
