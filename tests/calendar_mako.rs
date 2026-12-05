//! The shipped MaKo calendar agrees with mako-fristen's `BdewMaKo` on every day
//! 2000–2100 (frozen table in `tests/data`).

use std::collections::BTreeSet;

use bilarem::calendar::{MaKo, WorkingDays};
use jiff::civil::{Date, Weekday, date};

fn table() -> BTreeSet<Date> {
    include_str!("data/bdew_mako_non_working_weekdays.txt")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.trim().parse().unwrap())
        .collect()
}

#[test]
fn every_day_from_2000_to_2100_matches_the_frozen_table() {
    let off = table();
    assert_eq!(off.len(), 1543);
    let mut d = date(2000, 1, 1);
    let mut mismatches = Vec::new();
    while d <= date(2100, 12, 31) {
        let weekend = matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday);
        let expected = !weekend && !off.contains(&d);
        if MaKo.is_working_day(d) != expected {
            mismatches.push(d);
        }
        d = d.tomorrow().unwrap();
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first: {:?}",
        mismatches.len(),
        &mismatches[..mismatches.len().min(10)]
    );
}

#[test]
fn holidays_carry_their_names() {
    assert_eq!(MaKo::holiday(date(2027, 3, 26)), Some("Karfreitag"));
    assert_eq!(MaKo::holiday(date(2026, 11, 18)), Some("Buß- und Bettag"));
    assert_eq!(MaKo::holiday(date(2026, 12, 24)), Some("Heiligabend"));
    assert_eq!(MaKo::holiday(date(2026, 12, 23)), None);
}

#[test]
fn working_day_arithmetic() {
    // 2026-12-23 (Wed) + 1 skips 24.–27.12. (Heiligabend, Christmas, weekend)
    assert_eq!(MaKo.add_working_days(date(2026, 12, 23), 1).unwrap(), date(2026, 12, 28));
    assert_eq!(MaKo.add_working_days(date(2026, 12, 23), 0).unwrap(), date(2026, 12, 23));
    assert_eq!(MaKo.sub_working_days(date(2026, 12, 28), 1).unwrap(), date(2026, 12, 23));
    assert_eq!(MaKo.nth_working_day_of_month(date(2026, 11, 20), 4).unwrap(), date(2026, 11, 5));
}

#[test]
fn a_custom_calendar_plugs_in() {
    struct EveryDay;
    impl WorkingDays for EveryDay {
        fn is_working_day(&self, _: Date) -> bool {
            true
        }
    }
    assert_eq!(
        bilarem::deadlines::weather_data_due(date(2026, 10, 14), &EveryDay).unwrap(),
        date(2026, 11, 4)
    );
    struct Never;
    impl WorkingDays for Never {
        fn is_working_day(&self, _: Date) -> bool {
            false
        }
    }
    assert!(matches!(Never.add_working_days(date(2026, 1, 1), 1), Err(bilarem::Error::NoWorkingDay { .. })));
}
