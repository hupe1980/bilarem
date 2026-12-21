//! The data contract: rows and the other party's values from CSV, the JSON case, the
//! example files (005-data-contract).

use bilarem::limit::Limit;
use bilarem::settlement::{CsvProblem, Dialect, Plant, Reported, Row, lost_energy_from_csv, rows_from_csv};
use bilarem::{Direction, Error, Measure, Method, QuarterHour, Restriction, compare, settle};
use rust_decimal_macros::dec;

const ROWS: &str = include_str!("../examples/data/rows.csv");
const THEIRS: &str = include_str!("../examples/data/theirs.csv");

fn measure() -> Measure {
    Measure::new(
        "2026-07-14T10:00+02:00".parse().unwrap(),
        "2026-07-14T11:00+02:00".parse().unwrap(),
        Direction::Negative,
    )
    .unwrap()
}

fn qh(s: &str) -> QuarterHour {
    s.parse().unwrap()
}

fn problems(r: bilarem::Result<impl std::fmt::Debug>) -> Vec<CsvProblem> {
    match r {
        Err(Error::Csv { problems }) => problems,
        other => panic!("expected CSV problems, got {other:?}"),
    }
}

/// 005-data-contract/SR-001: each value lands in the column its header names.
#[test]
fn sr_001_the_example_rows_settle_to_the_readme_total() {
    let rows = rows_from_csv(ROWS).unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[0], Row::new(qh("2026-07-14T09:00+02:00")).actual(dec!(900)).theoretical(dec!(1000)));
    assert_eq!(
        rows[4],
        Row::new(qh("2026-07-14T10:00+02:00"))
            .actual(dec!(600))
            .restricted(Restriction::Redispatch)
            .theoretical(dec!(2000))
            .limit(Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) })
    );
    let s = settle(&measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    assert_eq!(s.total_kwh(), dec!(1297.5));
}

#[test]
fn german_excel_reads_like_english() {
    let german = ROWS
        .replace(',', ";")
        .replace("2026-07-14 ", "14.07.2026 ")
        .replace("QUARTER", "quarter")
        .replace("quarter;", "Quarter;");
    assert_eq!(rows_from_csv(&german).unwrap(), rows_from_csv(ROWS).unwrap());
}

#[test]
fn every_column_reads() {
    let rows = rows_from_csv(
        "\u{feff}quarter;actual_kw;partly_measured;restriction;theoretical_kw;irradiance_kw_m2;planned_kw;\
         limit;instructed_kw;market_kw;market_reported_at;available_kw;wind_bin_factor\r\n\
         \r\n\
         \"2026-07-14T10:00+02:00\";1,5;WAHR;other;2;0,8;3;toleration;;4;14.07.2026 09:05;5;0,97\r\n\
         2026-07-14 10:15;;;;;;;reference_profile;7;;;;\r\n",
    )
    .unwrap();
    let at = |s: &str| s.parse().unwrap();
    assert_eq!(
        rows,
        [
            Row {
                quarter: qh("2026-07-14T10:00+02:00"),
                actual_kw: Some(dec!(1.5)),
                partly_measured: true,
                restriction: Some(Restriction::Other),
                theoretical_kw: Some(dec!(2)),
                irradiance_kw_m2: Some(dec!(0.8)),
                planned_kw: Some(dec!(3)),
                limit: Some(Limit::Toleration { actual_kw: dec!(1.5) }),
                market: Some(Reported { kw: dec!(4), reported_at: at("2026-07-14T09:05+02:00") }),
                available_kw: Some(dec!(5)),
                wind_bin_factor: Some(dec!(0.97)),
            },
            Row::new(qh("2026-07-14T10:15+02:00")).limit(Limit::ReferenceProfile { instructed_kw: dec!(7) }),
        ]
    );
    let shouted = rows_from_csv(
        "QUARTER;LIMIT;Instructed_KW;Restriction\n2026-07-14 10:15;Reference_Profile;7;REDISPATCH\n",
    )
    .unwrap();
    assert_eq!(shouted[0].limit, rows[1].limit);
    assert_eq!(shouted[0].restriction, Some(Restriction::Redispatch));
    let restrictions = rows_from_csv(
        "quarter,restriction\n2026-07-14 10:00,market_adjustment\n2026-07-14 10:15,unavailability\n",
    )
    .unwrap();
    assert_eq!(restrictions[0].restriction, Some(Restriction::MarketAdjustment));
    assert_eq!(restrictions[1].restriction, Some(Restriction::Unavailability));
    // A short line without its quarter is reported, never dropped
    // (006-instructions-and-inputs/SR-003: found by cargo-mutants).
    let p = problems(rows_from_csv("actual_kw,quarter\n5\n"));
    assert_eq!(p, [CsvProblem { line: 2, field: 0, column: Some("quarter"), problem: "empty" }]);
    assert_eq!(p[0].to_string(), "line 2 (quarter): empty");
    assert_eq!(rows_from_csv("").unwrap(), []);
    assert_eq!(rows_from_csv("quarter\n").unwrap(), []);
}

/// 005-data-contract/SR-001: a number is refused rather than guessed.
#[test]
fn sr_001_numbers_are_refused_not_guessed() {
    for (text, value) in [
        ("quarter;actual_kw\n2026-07-14 10:00;1.500\n", "1.500"), // German thousands separator
        ("quarter;actual_kw\n2026-07-14 10:00;1.500,5\n", "1.500,5"),
        ("quarter,actual_kw\n2026-07-14 10:00,1e3\n", "1e3"),
        ("quarter,actual_kw\n2026-07-14 10:00,1_000\n", "1_000"),
        ("quarter,actual_kw\n2026-07-14 10:00,1.2.3\n", "1.2.3"),
        ("quarter,actual_kw\n2026-07-14 10:00,-\n", "-"),
        ("quarter,actual_kw\n2026-07-14 10:00,0x10\n", "0x10"),
    ] {
        let p = problems(rows_from_csv(text));
        assert_eq!(p.len(), 1, "{value}");
        assert_eq!((p[0].line, p[0].field, p[0].column), (2, 2, Some("actual_kw")), "{value}");
    }
    assert_eq!(
        problems(rows_from_csv("quarter;actual_kw\n2026-07-14 10:00;1.5\n"))[0].problem,
        "a point in a semicolon file: write the decimal comma and no thousands separator"
    );
    let rows = rows_from_csv("quarter,actual_kw\n2026-07-14 10:00,-1.25\n").unwrap();
    assert_eq!(rows[0].actual_kw, Some(dec!(-1.25)), "a sign is read; settle refuses negatives");
}

/// 005-data-contract/SR-002: a local time in the repeated or the skipped hour is refused.
#[test]
fn sr_002_ambiguous_local_times_are_refused() {
    let p = problems(rows_from_csv("quarter\n25.10.2026 02:30\n29.03.2026 02:15\n2026-10-25T02:30+01:00\n"));
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].problem, "a Berlin time that occurs twice: write the offset (+02:00 or +01:00)");
    assert_eq!(p[1].problem, "a Berlin time that does not exist");
    assert!(matches!(
        "2026-03-29 02:15".parse::<QuarterHour>(),
        Err(Error::LocalTime { repeated: false, .. })
    ));
    assert_eq!(
        "2026-10-25T02:30+01:00".parse::<QuarterHour>().unwrap(),
        "2026-10-25T01:30Z".parse::<QuarterHour>().unwrap()
    );
    assert!(matches!("tomorrow".parse::<QuarterHour>(), Err(Error::NotATime)));
    let p = problems(rows_from_csv("quarter\n9999-12-30T22:00Z\ntomorrow\n"));
    assert_eq!(
        p.iter().map(|p| p.problem).collect::<Vec<_>>(),
        ["out of range", "not a time: write 2026-07-14T10:00+02:00, 2026-07-14 10:00 or 14.07.2026 10:00"]
    );
}

/// 005-data-contract/SR-003: every problem at once, by place, without the caller's text.
#[test]
fn sr_003_every_problem_by_place_without_the_text() {
    let p = problems(rows_from_csv("quarter,<script>,actual_kw,quarter\n"));
    assert_eq!(
        p,
        [
            CsvProblem {
                line: 1,
                field: 2,
                column: None,
                problem: "unknown column; the columns are named as the row fields"
            },
            CsvProblem { line: 1, field: 4, column: Some("quarter"), problem: "column given twice" },
        ]
    );
    let err = rows_from_csv(
        "quarter,actual_kw,limit,instructed_kw,market_kw,market_reported_at\n\
         2026-07-14 10:00,abc<b>,request,,,\n\
         ,1,,5,,\n\
         2026-07-14 10:07,1,teleport,,1,\n\
         2026-07-14 10:15,1,,,,2026-07-14 10:00,extra\n",
    )
    .unwrap_err();
    let text = err.to_string();
    assert!(!text.contains("<b>") && !text.contains("teleport") && !text.contains("extra"), "{text}");
    let Error::Csv { problems } = err else { unreachable!() };
    let places: Vec<_> = problems.iter().map(|p| (p.line, p.field, p.column)).collect();
    assert_eq!(
        places,
        [
            (2, 2, Some("actual_kw")),
            (2, 3, Some("limit")),
            (3, 1, Some("quarter")),
            (3, 4, Some("instructed_kw")),
            (4, 1, Some("quarter")),
            (4, 3, Some("limit")),
            (4, 5, Some("market_kw")),
            (5, 6, Some("market_reported_at")),
            (5, 7, None),
        ]
    );
    assert!(text.starts_with("9 problems in the CSV: line 2, field 2 (actual_kw): not a number;"), "{text}");
    assert!(text.ends_with("Remedy: fix the fields listed: the header names the columns; numbers have a decimal point, or a decimal comma in a semicolon file, and no thousands separator"));
}

/// 011-bk8-final-text/SR-002: the old report-time column is refused with the reason.
#[test]
fn sr_002_an_unavailability_report_time_column_is_refused() {
    let found = problems(rows_from_csv(
        "quarter,available_kw,available_reported_at\n2026-07-14 10:00,5,2026-07-14 09:00\n",
    ));
    assert_eq!(
        found,
        [CsvProblem {
            line: 1,
            field: 3,
            column: Some("available_reported_at"),
            problem: "an unavailability counts whenever it was reported (BK8-26-001-A 2.5): drop the column",
        }]
    );
}

#[test]
fn at_most_100_problems() {
    let text: String =
        std::iter::once("quarter\n".to_owned()).chain((0..500).map(|_| "x\n".to_owned())).collect();
    assert_eq!(problems(rows_from_csv(&text)).len(), 100);
    let text: String =
        std::iter::once("quarter,kwh\n".to_owned()).chain((0..500).map(|_| "x,y\n".to_owned())).collect();
    assert_eq!(problems(lost_energy_from_csv(&text)).len(), 100);
}

#[test]
fn limits_read_the_values_they_need() {
    let read = |line: &str| {
        rows_from_csv(&format!("quarter,actual_kw,limit,instructed_kw\n2026-07-14 10:00,{line}\n"))
    };
    assert_eq!(
        read("5,request,6").unwrap()[0].limit,
        Some(Limit::Request { actual_kw: dec!(5), instructed_kw: dec!(6) })
    );
    for bad in ["5,request,", ",request,6", ",toleration,", "5,toleration,6", "5,reference_profile,", "5,,6"]
    {
        assert_eq!(problems(read(bad)).len(), 1, "{bad}");
    }
    // Another column's problem does not hide what the limit lacks.
    let p = problems(rows_from_csv("quarter,restriction,limit\n2026-07-14 10:00,bogus,request\n"));
    assert_eq!(p.iter().map(|p| p.column).collect::<Vec<_>>(), [Some("restriction"), Some("limit")]);
}

/// 005-data-contract/SR-001: the other party's values, and our own CSV read back.
#[test]
fn sr_001_their_values_and_our_csv_read_back() {
    let theirs = lost_energy_from_csv(THEIRS).unwrap();
    assert_eq!(theirs[2], (qh("2026-07-14T10:30+02:00"), dec!(637.5)));

    let rows = rows_from_csv(ROWS).unwrap();
    let ours = settle(&measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    let c = compare(&ours, &theirs).unwrap();
    assert_eq!(c.differences.len(), 1);
    assert_eq!(c.total_difference_kwh, dec!(37.5));

    for dialect in [Dialect::English, Dialect::German] {
        let back = lost_energy_from_csv(&ours.to_csv(dialect)).unwrap();
        assert!(compare(&ours, &back).unwrap().agrees(), "{dialect:?}");
    }
    let p = problems(lost_energy_from_csv("quarter_hour,kwh,quarter\n"));
    assert_eq!((p[0].field, p[0].problem), (3, "column given twice"));
    let p = problems(lost_energy_from_csv("time,value\n"));
    assert_eq!(p.len(), 2);
    let p = problems(lost_energy_from_csv("quarter,kwh\n2026-07-14 10:00,\n2026-07-14 10:05,1\n"));
    assert_eq!(p.iter().map(|p| p.problem).collect::<Vec<_>>(), ["empty", "not the start of a quarter hour"]);
}

#[cfg(feature = "serde")]
mod json {
    use super::*;
    use bilarem::Case;

    const CASE: &str = include_str!("../examples/data/case.json");

    #[test]
    fn the_example_case_settles_with_the_csv_rows() {
        let mut case: Case = serde_json::from_str(CASE).unwrap();
        assert!(case.rows.is_empty());
        case.rows = rows_from_csv(ROWS).unwrap();
        assert_eq!(case.settle().unwrap().total_kwh(), dec!(1297.5));
        let again: Case = serde_json::from_str(&serde_json::to_string(&case).unwrap()).unwrap();
        assert_eq!(again, case);
    }

    #[test]
    fn plants_read_with_defaults() {
        let plant = |json: &str| serde_json::from_str::<Plant>(json);
        assert_eq!(
            plant(r#"{"kind":"wind_onshore","rated_kw":"3000"}"#).unwrap(),
            Plant::wind_onshore(dec!(3000))
        );
        assert_eq!(
            plant(r#"{"kind":"wind_onshore","rated_kw":"3000","installed_kw":"3200"}"#).unwrap(),
            Plant::wind_onshore(dec!(3000)).with_installed_kw(dec!(3200))
        );
        assert_eq!(
            plant(r#"{"kind":"solar","rated_kw":"1000","inverter_kw":"950"}"#).unwrap(),
            Plant::solar(dec!(1000), dec!(950))
        );
        assert_eq!(
            serde_json::to_string(&Plant::wind_offshore(dec!(9500))).unwrap(),
            r#"{"kind":"wind_offshore","rated_kw":"9500"}"#
        );
    }

    /// 005-data-contract/SR-007: typos and inconsistent plants are refused.
    #[test]
    fn sr_007_unknown_fields_and_inconsistent_plants_are_refused() {
        for json in [
            r#"{"kind":"solar","rated_kw":"1000"}"#,
            r#"{"kind":"wind_onshore","rated_kw":"1000","inverter_kw":"900"}"#,
            r#"{"kind":"solar","rated_kw":"1000","inverter_kw":"900","installed_kw":"1100"}"#,
            r#"{"kind":"wind_onshore","rated_kw":"1000","rated":"1"}"#,
        ] {
            assert!(serde_json::from_str::<Plant>(json).is_err(), "{json}");
        }
        let typo = CASE.replace("\"method\"", "\"methode\"");
        assert!(serde_json::from_str::<Case>(&typo).is_err());
        let row = r#"{"quarter":"2026-07-14T10:00+02:00","fully_measured":true}"#;
        assert!(serde_json::from_str::<Row>(row).is_err(), "the old field name is refused, not ignored");
        let measure = CASE.replace("\"direction\"", "\"ramp\": 1, \"direction\"");
        assert!(serde_json::from_str::<Case>(&measure).is_err());
    }

    /// 011-bk8-final-text/SR-002: an unavailability carries no report time.
    #[test]
    fn sr_002_an_unavailability_with_a_report_time_is_refused_in_json() {
        let old = r#"{"quarter":"2026-07-14T10:00+02:00","available":{"kw":"5","reported_at":"2026-07-14T07:00Z"}}"#;
        let err = serde_json::from_str::<Row>(old).unwrap_err().to_string();
        assert!(err.contains("unknown field `available`"), "{err}");
        let row: Row =
            serde_json::from_str(r#"{"quarter":"2026-07-14T10:00+02:00","available_kw":"5"}"#).unwrap();
        assert_eq!(row.available_kw, Some(dec!(5)));
    }
}
