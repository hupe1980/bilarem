//! The `serde` feature: decimals as strings, instants as RFC 3339, quarter hours and
//! measures validated when deserialized.
#![cfg(feature = "serde")]

use bilarem::{Direction, Measure, QuarterHour, wind};
use rust_decimal_macros::dec;

#[test]
fn results_serialize_with_decimals_as_strings() {
    let r = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(2000),
        correction: wind::Correction::Ratio { actual_kw: dec!(1800), theoretical_kw: dec!(2000) },
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(600),
        rated_kw: dec!(3000),
    })
    .unwrap();
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["kwh"], "300.00");
    assert_eq!(v["binding"], "corrected_theoretical");
}

#[test]
fn quarter_hours_and_measures_are_validated() {
    let q: QuarterHour = serde_json::from_str("\"2026-09-14T12:00:00Z\"").unwrap();
    assert_eq!(serde_json::to_string(&q).unwrap(), "\"2026-09-14T12:00:00Z\"");
    assert!(serde_json::from_str::<QuarterHour>("\"2026-09-14T12:01:00Z\"").is_err());

    let m = Measure::new(
        "2026-09-14T12:00Z".parse().unwrap(),
        "2026-09-14T13:00Z".parse().unwrap(),
        Direction::Negative,
    )
    .unwrap();
    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<Measure>(&json).unwrap(), m);
    let empty = json.replace("13:00:00Z", "12:00:00Z");
    assert!(serde_json::from_str::<Measure>(&empty).is_err());
    // 006-instructions-and-inputs/SR-001: the instruction's own instants, every quarter
    // hour touched counted whole.
    let inside = json.replace("12:00:00Z", "12:07:00Z").replace("13:00:00Z", "12:52:00Z");
    assert_eq!(serde_json::from_str::<Measure>(&inside).unwrap(), m);
}

#[test]
fn rows_read_from_json_and_settlements_write_their_total() {
    use bilarem::settlement::{Plant, Row};
    use bilarem::{Direction, Measure, Method, settle};
    let rows: Vec<Row> = serde_json::from_str(
        r#"[
            {"quarter": "2026-07-14T09:45+02:00", "actual_kw": "500"},
            {"quarter": "2026-07-14T10:00+02:00", "limit": {"case": "reference_profile", "instructed_kw": "300"}}
        ]"#,
    )
    .unwrap();
    let m = Measure::new(
        "2026-07-14T10:00+02:00".parse().unwrap(),
        "2026-07-14T10:15+02:00".parse().unwrap(),
        Direction::Negative,
    )
    .unwrap();
    let s = settle(&m, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows).unwrap();
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["total_kwh"], "50.00");
    assert_eq!(json["basis"]["kind"], "last_unrestricted");
}
