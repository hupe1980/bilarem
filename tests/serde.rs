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

#[test]
fn tagged_variants_reject_fields_of_another_variant() {
    // 009-strict-json/SR-001: refused, not dropped, also on a variant without fields.
    use bilarem::{deadlines::WeatherOrigin, limit::Limit, method::Election};
    fn unknown<T: serde::de::DeserializeOwned + std::fmt::Debug>(json: &str, field: &str) {
        let e = serde_json::from_str::<T>(json).unwrap_err().to_string();
        assert!(e.contains(&format!("unknown field `{field}`")), "{json}: {e}");
    }
    unknown::<Limit>(r#"{"case":"toleration","actual_kw":"300","instructed_kw":"500"}"#, "instructed_kw");
    unknown::<Election>(
        r#"{"kind":"annual","method":"exact","declared_on":"2026-11-02","from":"2027-01-01"}"#,
        "from",
    );
    unknown::<WeatherOrigin>(r#"{"origin":"substitute","delivered_on":"2026-11-03"}"#, "delivered_on");
    unknown::<wind::Correction>(r#"{"kind":"bin","factor":"0.9215","actual_kw":"1"}"#, "actual_kw");

    let sub: WeatherOrigin = serde_json::from_str(r#"{"origin":"substitute"}"#).unwrap();
    assert_eq!(serde_json::to_string(&sub).unwrap(), r#"{"origin":"substitute"}"#);
}

#[test]
fn the_wind_bin_correction_round_trips() {
    let c = wind::Correction::Bin { factor: dec!(0.9215) };
    let json = serde_json::to_string(&c).unwrap();
    assert_eq!(json, r#"{"kind":"bin","factor":"0.9215"}"#);
    assert_eq!(serde_json::from_str::<wind::Correction>(&json).unwrap(), c);
}

/// 010-unambiguous-inputs/SR-002, SR-003: factors from JSON pass the checks of factors from
/// code, for every source, before anything is resolved.
#[test]
fn wind_bin_factors_from_json_are_checked() {
    use bilarem::wind::bin::{Bin, Factors, Sources};

    let json = r#"{"month":[{"bin":10,"factor":"0"},{"bin":11,"factor":"1.2"}],"previous_month":[],"following_month":[],"twelve_month_mean":[{"bin":10,"factor":"0.9"}]}"#;
    let sources: Sources = serde_json::from_str(json).unwrap();
    assert_eq!(sources.month.get(Bin::from_index(11)), Some(dec!(1.2)));
    assert_eq!(serde_json::to_string(&sources).unwrap(), json);

    let refused = |bad: &str| {
        for source in ["month", "previous_month", "following_month", "twelve_month_mean"] {
            let fields = ["month", "previous_month", "following_month", "twelve_month_mean"].map(|f| {
                format!("\"{f}\":{}", if f == source { bad } else { r#"[{"bin":10,"factor":"1"}]"# })
            });
            let err = serde_json::from_str::<Sources>(&format!("{{{}}}", fields.join(","))).unwrap_err();
            let alone = serde_json::from_str::<Factors>(bad).unwrap_err();
            assert_eq!(err.to_string().split(" at line").next(), alone.to_string().split(" at line").next());
        }
        serde_json::from_str::<Factors>(bad).unwrap_err().to_string()
    };
    for twice in [
        r#"[{"bin":10,"factor":"0.8"},{"bin":10,"factor":"1.2"}]"#,
        r#"[{"bin":10,"factor":"1.2"},{"bin":10,"factor":"0.8"}]"#,
    ] {
        let err = refused(twice);
        assert!(err.contains("bin 10 (5.0 m/s) has more than one power factor"), "{err}");
    }
    let err = refused(r#"[{"bin":11,"factor":"-0.1"}]"#);
    assert!(err.contains("bin 11 (5.5 m/s) has a negative power factor"), "{err}");
    refused(r#"[{"bin":-3,"factor":"0.5"}]"#);
    let err = refused(r#"[{"bin":1,"factor":"0.5","kw":"1"}]"#);
    assert!(err.contains("unknown field `kw`"), "{err}");

    let err = serde_json::from_str::<Sources>(r#"{"month":[],"following_month":[],"twelve_month_mean":[]}"#);
    assert!(err.unwrap_err().to_string().contains("missing field `previous_month`"));
}

/// Every type that deserializes rejects unknown fields, or delegates to one that does
/// (`transparent`, `from`, `try_from`).
#[test]
#[allow(clippy::disallowed_methods, reason = "reads the crate's own sources")]
fn every_deserialized_type_is_strict() {
    // 009-strict-json/SR-002
    fn walk(dir: &std::path::Path, bad: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, bad);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !(line.contains("derive(") && line.contains("Deserialize")) {
                    continue;
                }
                let item = lines[i..].iter().position(|l| l.contains("struct ") || l.contains("enum "));
                let attrs = lines[i..=i + item.unwrap()].join("\n");
                let strict = ["deny_unknown_fields", "transparent", "from = ", "try_from = "];
                if !strict.iter().any(|s| attrs.contains(s)) {
                    bad.push(format!("{}:{}", path.display(), i + 1));
                }
            }
        }
    }
    let mut bad = Vec::new();
    walk(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut bad);
    assert!(bad.is_empty(), "Deserialize without deny_unknown_fields: {bad:?}");
}
