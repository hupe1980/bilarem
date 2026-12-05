//! Settling one measure in one call: every method of chapter 3 equals its rule, the
//! issues come all at once, the trace and CSV carry the numbers, and compare finds exactly
//! the differences (002-measure-settlement).

#![allow(clippy::arithmetic_side_effects, reason = "test arithmetic on small known values")]
#![allow(
    clippy::disallowed_methods,
    reason = "002-measure-settlement/SR-003 measures elapsed time; the library never reads the clock"
)]

use std::time::{Duration, Instant};

use bilarem::limit::Limit;
use bilarem::settlement::{Basis, Dialect, Issue, IssueKind, Plant, Row, Settlement};
use bilarem::{
    Binding, Chapter, Direction, Error, Measure, Method, QuarterHour, Restriction, compare, dispatchable,
    settle, solar, wind,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn qh(s: &str) -> QuarterHour {
    s.parse().unwrap()
}

/// `n` quarter hours from `start`.
fn run(start: &str, n: usize) -> Vec<QuarterHour> {
    std::iter::successors(Some(qh(start)), |q| q.next()).take(n).collect()
}

fn measure(start: &str, end: &str, direction: Direction) -> Measure {
    Measure::new(start.parse().unwrap(), end.parse().unwrap(), direction).unwrap()
}

fn curtailed(kw: Decimal) -> Limit {
    Limit::Request { actual_kw: kw, instructed_kw: kw }
}

const THEO: [Decimal; 4] = [dec!(2000), dec!(2100), dec!(3500), dec!(1000)];

/// Acceptance 1 of US1: a 3 MW turbine, the hour before at 90 % of theory.
fn wind_rows() -> Vec<Row> {
    let mut rows: Vec<Row> = run("2026-07-14T09:00+02:00", 4)
        .into_iter()
        .map(|q| Row::new(q).actual(dec!(900)).theoretical(dec!(1000)))
        .collect();
    for (q, theo) in run("2026-07-14T10:00+02:00", 4).into_iter().zip(THEO) {
        rows.push(
            Row::new(q)
                .actual(dec!(600))
                .restricted(Restriction::Redispatch)
                .theoretical(theo)
                .limit(curtailed(dec!(600))),
        );
    }
    rows
}

fn wind_measure() -> Measure {
    measure("2026-07-14T10:00+02:00", "2026-07-14T11:00+02:00", Direction::Negative)
}

fn wind_simplified() -> Settlement {
    settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &wind_rows()).unwrap()
}

fn kwh(s: &Settlement) -> Vec<Decimal> {
    s.quarters().iter().map(|q| q.result.kwh()).collect()
}

#[test]
fn us1_wind_simplified_settles_in_one_call() {
    let s = wind_simplified();
    let Basis::Window(w) = s.basis() else { panic!("{:?}", s.basis()) };
    assert_eq!(w.side, wind::Side::Before);
    assert_eq!(w.correction_factor().unwrap(), dec!(0.9));
    assert_eq!(kwh(&s), [dec!(300), dec!(322.5), dec!(600), dec!(75)]);
    assert_eq!(s.quarters().get(2).unwrap().result.binding(), Binding::RatedCap);
    assert_eq!(s.total_kwh(), dec!(1297.5));
    assert_eq!(s.chapter(), Chapter::WIND_SIMPLIFIED);
    for (q, theo) in s.quarters().iter().zip(THEO) {
        let by_hand = wind::exact(&wind::ExactInputs {
            theoretical_kw: theo,
            correction: w.into(),
            market_kw: None,
            available_kw: None,
            limit_kw: dec!(600),
            rated_kw: dec!(3000),
        })
        .unwrap();
        assert_eq!(q.result, by_hand);
    }
}

#[test]
fn rows_in_any_order_settle_the_same() {
    let mut rows = wind_rows();
    rows.reverse();
    rows.rotate_left(3);
    let s = settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    assert_eq!(s, wind_simplified());
}

#[test]
fn us1_wind_exact_uses_the_same_window_and_its_own_chapter() {
    let s = settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Exact, &wind_rows()).unwrap();
    assert_eq!(s.total_kwh(), dec!(1297.5));
    assert_eq!(s.chapter(), Chapter::WIND_EXACT);
}

#[test]
fn us1_solar_exact_skips_a_day_with_another_measure() {
    let plant = Plant::solar(dec!(1000), dec!(950));
    let mut rows = Vec::new();
    // Two days before: clear. The day before: as clear, but another measure at 12:00.
    for (day, measured) in [("2026-07-13", false), ("2026-07-14", true)] {
        for q in run(&format!("{day}T10:00+02:00"), 8) {
            rows.push(Row::new(q).actual(dec!(600)).irradiance(dec!(0.6)));
        }
        if measured {
            rows.push(
                Row::new(qh(&format!("{day}T12:00+02:00")))
                    .actual(dec!(300))
                    .restricted(Restriction::Redispatch),
            );
        }
    }
    for q in run("2026-07-15T10:00+02:00", 4) {
        rows.push(Row::new(q).irradiance(dec!(0.7)).limit(curtailed(dec!(200))));
    }
    let m = measure("2026-07-15T10:00+02:00", "2026-07-15T11:00+02:00", Direction::Negative);
    let s = settle(&m, &plant, Method::Exact, &rows).unwrap();
    let Basis::Day(day) = s.basis() else { panic!("{:?}", s.basis()) };
    assert_eq!(day.date.to_string(), "2026-07-13");
    let by_hand = solar::exact(&solar::ExactInputs {
        irradiance_kw_m2: dec!(0.7),
        reference: day.into(),
        inverter_kw: dec!(950),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(200),
        rated_kw: dec!(1000),
    })
    .unwrap();
    assert!(s.quarters().iter().all(|q| q.result == by_hand));
    assert_eq!(s.total_kwh(), dec!(500)); // (600 × 0.7 ÷ 0.6 − 200) × ¼ h × 4
}

#[test]
fn us1_wind_flat_rate_carries_p0_forward() {
    let rows = [
        Row::new(qh("2026-07-14T09:30+02:00")).actual(dec!(1500)),
        Row::new(qh("2026-07-14T09:45+02:00")).actual(dec!(1400)).partly_measured(),
        Row::new(qh("2026-07-14T10:00+02:00")).limit(curtailed(dec!(600))),
    ];
    let m = measure("2026-07-14T10:00+02:00", "2026-07-14T10:15+02:00", Direction::Negative);
    let s = settle(&m, &Plant::wind_onshore(dec!(3000)), Method::FlatRate, &rows).unwrap();
    let Basis::LastUnrestricted(p0) = s.basis() else { panic!("{:?}", s.basis()) };
    assert_eq!((p0.quarter, p0.actual_kw), (qh("2026-07-14T09:30+02:00"), dec!(1500)));
    let by_hand = wind::flat_rate(&wind::FlatRateInputs {
        last_unrestricted_kw: dec!(1500),
        installed_kw: dec!(3000),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(600),
    })
    .unwrap();
    assert_eq!(s.quarters().first().unwrap().result, by_hand);
    assert_eq!(s.total_kwh(), dec!(225));
}

#[test]
fn us1_dispatchable_exact_positive_is_never_above_zero() {
    let rows: Vec<Row> = run("2026-07-14T10:00+02:00", 2)
        .into_iter()
        .map(|q| {
            Row::new(q)
                .planned(dec!(400))
                .limit(Limit::Request { actual_kw: dec!(600), instructed_kw: dec!(600) })
        })
        .collect();
    let m = measure("2026-07-14T10:00+02:00", "2026-07-14T10:30+02:00", Direction::Positive);
    let s = settle(&m, &Plant::non_fluctuating(dec!(1000)), Method::Exact, &rows).unwrap();
    assert_eq!(s.basis(), &Basis::Plan);
    assert!(s.quarters().iter().all(|q| q.result.kwh() <= Decimal::ZERO));
    assert_eq!(
        s.quarters().first().unwrap().result,
        dispatchable::exact(dec!(400), dec!(600), Direction::Positive).unwrap()
    );
    assert_eq!(s.total_kwh(), dec!(-100));
}

#[test]
fn us1_dispatchable_flat_rate_equals_its_rule() {
    let rows = [
        Row::new(qh("2026-07-14T09:45+02:00")).actual(dec!(1200)),
        Row::new(qh("2026-07-14T10:00+02:00"))
            .available(dec!(1100), "2026-07-14T08:00+02:00".parse().unwrap())
            .limit(curtailed(dec!(300))),
    ];
    let m = measure("2026-07-14T10:00+02:00", "2026-07-14T10:15+02:00", Direction::Negative);
    let s = settle(&m, &Plant::non_fluctuating(dec!(1500)), Method::FlatRate, &rows).unwrap();
    let by_hand =
        dispatchable::flat_rate(dec!(1200), Some(dec!(1100)), dec!(300), Direction::Negative).unwrap();
    assert_eq!(s.quarters().first().unwrap().result, by_hand);
    assert_eq!(s.total_kwh(), dec!(200));
}

#[test]
fn us1_wind_bin_uses_each_quarter_hours_factor() {
    let rows: Vec<Row> = run("2026-07-14T10:00+02:00", 2)
        .into_iter()
        .zip([dec!(0.9), dec!(0.8)])
        .map(|(q, f)| Row::new(q).theoretical(dec!(2000)).wind_bin_factor(f).limit(curtailed(dec!(600))))
        .collect();
    let m = measure("2026-07-14T10:00+02:00", "2026-07-14T10:30+02:00", Direction::Negative);
    let s = settle(&m, &Plant::wind_offshore(dec!(3000)), Method::WindBin, &rows).unwrap();
    assert_eq!(s.basis(), &Basis::WindBin);
    assert_eq!(kwh(&s), [dec!(300), dec!(250)]);
    assert_eq!(s.chapter(), Chapter::WIND_BIN);
}

#[test]
fn us1_solar_flat_rate_equals_its_rule() {
    let q = qh("2026-07-14T12:00+02:00");
    let rows = [Row::new(q).limit(curtailed(dec!(100)))];
    let m = measure("2026-07-14T12:00+02:00", "2026-07-14T12:15+02:00", Direction::Negative);
    let s = settle(&m, &Plant::solar(dec!(1000), dec!(950)), Method::FlatRate, &rows).unwrap();
    let by_hand = solar::flat_rate(&solar::FlatRateInputs {
        quarter: q,
        installed_kw: dec!(1000),
        inverter_kw: dec!(950),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(100),
    })
    .unwrap();
    assert_eq!(s.basis(), &Basis::PlantFactor);
    assert_eq!(s.quarters().first().unwrap().result, by_hand);
}

#[test]
fn no_window_returns_the_rules_error_with_its_remedy() {
    let rows: Vec<Row> = wind_rows().into_iter().filter(|r| r.limit.is_some()).collect();
    let err = settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Exact, &rows).unwrap_err();
    assert!(matches!(err, Error::NoComparisonWindow { .. }), "{err}");
}

/// 002-measure-settlement/SR-004: a method the plant kind does not have is refused.
#[test]
fn sr_004_method_not_for_the_plant_kind_is_refused() {
    let rows = wind_rows();
    for plant in [Plant::wind_onshore(dec!(3000)), Plant::solar(dec!(1000), dec!(950))] {
        let err = settle(&wind_measure(), &plant, Method::WindBin, &rows).unwrap_err();
        assert!(matches!(err, Error::MethodNotAdmissible { method: Method::WindBin, .. }), "{err}");
        assert!(err.to_string().contains("offshore"));
    }
    let err =
        settle(&wind_measure(), &Plant::non_fluctuating(dec!(1000)), Method::Simplified, &rows).unwrap_err();
    assert!(matches!(err, Error::MethodNotAdmissible { method: Method::Simplified, .. }), "{err}");
}

/// 002-measure-settlement/SR-001: every problem at once, sorted, naming the field.
#[test]
fn sr_001_every_issue_in_one_report() {
    let [q0, q1, q2, q3]: [QuarterHour; 4] = run("2026-07-14T10:00+02:00", 4).try_into().unwrap();
    let full = |q| Row::new(q).theoretical(dec!(2000)).limit(curtailed(dec!(600)));
    let rows = [Row::new(q0).theoretical(dec!(2000)), full(q2), full(q2)];
    let err =
        settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap_err();
    let Error::Rows { issues } = &err else { panic!("{err}") };
    assert_eq!(
        issues,
        &[
            Issue { quarter: q0, kind: IssueKind::MissingValue("limit") },
            Issue { quarter: q1, kind: IssueKind::MissingRow },
            Issue { quarter: q2, kind: IssueKind::Duplicate },
            Issue { quarter: q3, kind: IssueKind::MissingRow },
        ]
    );
    let text = err.to_string();
    assert!(text.starts_with("4 problems in the rows: 2026-07-14 10:00+02:00 lacks limit;"), "{text}");
    assert!(text.contains("Remedy:"), "{text}");

    let err = settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &[]).unwrap_err();
    let Error::Rows { issues } = err else { panic!() };
    assert_eq!(issues.len(), 4);
    assert!(issues.iter().all(|i| i.kind == IssueKind::MissingRow));
}

#[test]
fn values_outside_the_measure_are_optional() {
    // Theoretical values missing outside the measure only remove candidates.
    let mut rows = wind_rows();
    rows.push(Row::new(qh("2026-07-14T08:45+02:00")).actual(dec!(900)));
    assert_eq!(
        settle(&wind_measure(), &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows)
            .unwrap()
            .total_kwh(),
        dec!(1297.5)
    );
}

/// 002-measure-settlement/SR-007: the trace names plant, method, chapter, direction,
/// basis and rule set.
#[test]
fn sr_007_the_trace_explains_the_settlement() {
    let text = wind_simplified().to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines.first().copied(),
        Some(
            "Lost energy of one onshore wind TR, simplified method (vereinfachte Spitzabrechnung) (BilAReM 3.2.2.2)"
        )
    );
    assert!(
        text.contains(
            "Measure: 2026-07-14 10:00+02:00 to 2026-07-14 11:00+02:00, negative redispatch, 4 quarter hours"
        ),
        "{text}"
    );
    assert!(text.contains("Basis: comparison window before the measure"), "{text}");
    assert!(text.contains("KF 0.9"), "{text}");
    assert!(text.contains("Rule set: BilAReM"), "{text}");
    assert!(text.contains("2026-07-14 10:30+02:00  P_nenn"), "{text}");
    assert!(
        lines.last().unwrap().starts_with("Total") && lines.last().unwrap().ends_with("1297.500"),
        "{text}"
    );
}

/// Every settlement these tests build, for the CSV checks.
fn every_settlement() -> Vec<Settlement> {
    let mut all = vec![wind_simplified()];
    let night = measure("2026-10-25T00:00Z", "2026-10-25T02:00Z", Direction::Positive);
    let mut rows = vec![Row::new(qh("2026-10-24T23:45Z")).actual(dec!(500))];
    rows.extend(
        night.quarter_hours().map(|q| Row::new(q).planned(dec!(400)).limit(curtailed(dec!(612.3456)))),
    );
    all.push(settle(&night, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows).unwrap());
    all.push(settle(&night, &Plant::non_fluctuating(dec!(1000)), Method::Exact, &rows).unwrap());

    // Every method of every plant kind, both directions, from rows that carry every value.
    let full = |q| {
        Row::new(q)
            .actual(dec!(900))
            .theoretical(dec!(1000))
            .irradiance(dec!(0.6))
            .planned(dec!(800))
            .wind_bin_factor(dec!(0.95))
    };
    let plants = [
        Plant::wind_onshore(dec!(3000)),
        Plant::wind_offshore(dec!(3000)),
        Plant::solar(dec!(1000), dec!(950)),
        Plant::non_fluctuating(dec!(1000)),
    ];
    for direction in [Direction::Negative, Direction::Positive] {
        let m = measure("2026-07-14T12:00+02:00", "2026-07-14T13:00+02:00", direction);
        let rows: Vec<Row> = run("2026-07-13T06:00+02:00", 124)
            .into_iter()
            .map(|q| {
                if m.contains(q) {
                    full(q).restricted(Restriction::Redispatch).limit(curtailed(dec!(333.3)))
                } else {
                    full(q)
                }
            })
            .collect();
        for plant in &plants {
            for method in [Method::Exact, Method::Simplified, Method::FlatRate, Method::WindBin] {
                match settle(&m, plant, method, &rows) {
                    Ok(s) => all.push(s),
                    Err(Error::MethodNotAdmissible { .. }) => {}
                    Err(e) => panic!("{:?} {method:?}: {e}", plant.kind()),
                }
            }
        }
    }
    assert_eq!(all.len(), 3 + 2 * 12); // 3 + 4 + 3 + 2 method and kind pairs
    all
}

fn parse_csv(csv: &str, dialect: Dialect) -> Vec<(QuarterHour, Decimal)> {
    let sep = if dialect == Dialect::German { ';' } else { ',' };
    csv.split("\r\n")
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split(sep).collect();
            assert_eq!(fields.len(), 6, "{line}");
            let kwh = fields.last().unwrap().replace(',', ".");
            (qh(fields.first().unwrap()), kwh.parse().unwrap())
        })
        .collect()
}

#[test]
fn us3_csv_round_trips_in_both_dialects() {
    for s in every_settlement() {
        let rounded: Vec<(QuarterHour, Decimal)> =
            s.quarters().iter().map(|q| (q.quarter, q.result.rounded_kwh())).collect();
        for dialect in [Dialect::English, Dialect::German] {
            assert_eq!(parse_csv(&s.to_csv(dialect), dialect), rounded);
        }
    }
    let german = wind_simplified().to_csv(Dialect::German);
    assert!(
        german.starts_with("Viertelstunde;Bindender Term;Wert kW;P_lim kW;Kappung kWh;Ausfallarbeit kWh\r\n")
    );
    assert!(
        german.contains("2026-07-14T10:15:00+02:00;corrected_theoretical;1890;600;0,000;322,500\r\n"),
        "{german}"
    );
    let english = wind_simplified().to_csv(Dialect::English);
    assert!(
        english.contains("2026-07-14T10:15:00+02:00,corrected_theoretical,1890,600,0.000,322.500\r\n"),
        "{english}"
    );
}

#[test]
fn the_repeated_hour_is_unambiguous() {
    let s = every_settlement().into_iter().nth(1).unwrap();
    let csv = s.to_csv(Dialect::English);
    assert!(
        csv.contains("2026-10-25T02:00:00+02:00,") && csv.contains("2026-10-25T02:00:00+01:00,"),
        "{csv}"
    );
    assert!(s.to_string().contains("2026-10-25 02:45+01:00"));
}

/// 002-measure-settlement/SR-005: only generated values, nothing a spreadsheet executes.
#[test]
fn sr_005_csv_fields_are_inert() {
    for s in every_settlement() {
        for dialect in [Dialect::English, Dialect::German] {
            let sep = if dialect == Dialect::German { ';' } else { ',' };
            for line in s.to_csv(dialect).split("\r\n").skip(1).filter(|l| !l.is_empty()) {
                let fields: Vec<&str> = line.split(sep).collect();
                assert_eq!(fields.len(), 6);
                for field in fields {
                    assert!(!field.is_empty());
                    assert!(!field.starts_with(['=', '+', '@', '\t', '\r']), "{field}");
                    assert!(!field.contains(['"', '\n']), "{field}");
                    if let Some(rest) = field.strip_prefix('-') {
                        assert!(rest.starts_with(|c: char| c.is_ascii_digit()), "{field}");
                    }
                    assert!(field.is_ascii(), "{field}");
                }
            }
        }
    }
}

fn theirs_of(s: &Settlement) -> Vec<(QuarterHour, Decimal)> {
    s.quarters().iter().map(|q| (q.quarter, q.result.kwh())).collect()
}

#[test]
fn us4_equal_values_agree() {
    let s = wind_simplified();
    let c = compare(&s, &theirs_of(&s)).unwrap();
    assert!(c.agrees());
    assert_eq!(c.total_difference_kwh, Decimal::ZERO);
    assert_eq!(c.to_string(), "Agreed: 1297.500 kWh on both sides");
}

#[test]
fn us4_a_difference_and_a_gap_are_flagged() {
    let s = wind_simplified();
    let mut theirs = theirs_of(&s);
    theirs.get_mut(1).unwrap().1 += dec!(1);
    let gone = theirs.pop().unwrap().0;
    let c = compare(&s, &theirs).unwrap();
    assert_eq!(c.differences.len(), 1);
    let d = c.differences.first().unwrap();
    assert_eq!(
        (d.quarter, d.difference_kwh, d.binding),
        (qh("2026-07-14T10:15+02:00"), dec!(1), Binding::CorrectedTheoretical)
    );
    assert_eq!(c.missing_theirs, [gone]);
    assert_eq!(c.total_difference_kwh, dec!(-74)); // +1, and their 75 kWh missing
    let text = c.to_string();
    assert!(text.starts_with("Differ by -74.000 kWh: theirs 1223.500 kWh, ours 1297.500 kWh"), "{text}");
    assert!(text.contains("+1.000"), "{text}");
    assert!(text.contains("Missing on their side:\n  2026-07-14 10:45+02:00"), "{text}");
}

#[test]
fn us4_their_extra_quarter_hour_is_missing_on_ours() {
    let s = wind_simplified();
    let mut theirs = theirs_of(&s);
    theirs.push((qh("2026-07-14T11:00+02:00"), dec!(12)));
    let c = compare(&s, &theirs).unwrap();
    assert_eq!(c.missing_ours, [(qh("2026-07-14T11:00+02:00"), dec!(12))]);
    assert!(c.to_string().contains("Missing on our side:"));
}

/// 002-measure-settlement/SR-006: both sides rounded alike, duplicates refused.
#[test]
fn sr_006_rounding_noise_agrees_and_duplicates_are_refused() {
    let s = wind_simplified();
    let noisy: Vec<_> = theirs_of(&s).into_iter().map(|(q, v)| (q, v + dec!(0.0004))).collect();
    assert!(compare(&s, &noisy).unwrap().agrees());
    let mut twice = theirs_of(&s);
    twice.push(*twice.first().unwrap());
    assert!(matches!(compare(&s, &twice), Err(Error::DuplicateQuarterHour { .. })));
}

/// 002-measure-settlement/SR-002: an absurd value is an overflow error, not a panic.
#[test]
fn sr_002_overflow_is_an_error() {
    let rows = [Row::new(qh("2026-07-14T10:00+02:00"))
        .theoretical(Decimal::MAX)
        .wind_bin_factor(Decimal::MAX)
        .limit(curtailed(Decimal::MIN))];
    let m = measure("2026-07-14T10:00+02:00", "2026-07-14T10:15+02:00", Direction::Negative);
    let err = settle(&m, &Plant::wind_offshore(Decimal::MAX), Method::WindBin, &rows).unwrap_err();
    assert!(matches!(err, Error::Overflow { .. }), "{err}");
    assert!(err.chapter().is_some());
}

/// A month of rows around a 24-hour measure (SC-007), and five years of them.
fn large(days_before: i64) -> (Measure, Vec<Row>) {
    let m = measure("2026-07-14T00:00+02:00", "2026-07-15T00:00+02:00", Direction::Negative);
    let start = m.start().start().checked_sub(jiff::SignedDuration::from_hours(24 * days_before)).unwrap();
    let rows = std::iter::successors(QuarterHour::new(start).ok(), |q| q.next())
        .take_while(|q| *q < m.start() || m.contains(*q))
        .map(|q| {
            let row = Row::new(q).actual(dec!(900)).theoretical(dec!(1000));
            if m.contains(q) {
                row.restricted(Restriction::Redispatch).limit(curtailed(dec!(600)))
            } else {
                row
            }
        })
        .collect();
    (m, rows)
}

/// 002-measure-settlement/SR-003: a 24-hour measure with a month of rows settles in
/// under 50 ms in an optimised build (`cargo test --release -- --ignored`).
#[test]
#[ignore = "timing: run with --release"]
fn sr_003_a_month_of_rows_in_under_50_ms() {
    let (m, rows) = large(30);
    let t = Instant::now();
    let s = settle(&m, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    assert!(t.elapsed() < Duration::from_millis(50), "{:?}", t.elapsed());
    assert_eq!(s.quarters().len(), 96);
}

/// 002-measure-settlement/SR-003: five years of rows settle and compare within a second.
#[test]
fn sr_003_five_years_of_rows_in_under_a_second() {
    let (m, rows) = large(1826);
    assert!(rows.len() > 175_000);
    let theirs: Vec<(QuarterHour, Decimal)> = rows.iter().map(|r| (r.quarter, dec!(1))).collect();
    let t = Instant::now();
    let s = settle(&m, &Plant::wind_onshore(dec!(3000)), Method::Simplified, &rows).unwrap();
    let c = compare(&s, &theirs).unwrap();
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert_eq!(c.missing_ours.len(), rows.len() - 96);
}

/// 003-location-and-clearing/SR-006: the clearing threshold is |theirs − ours| ≥ 100 kWh.
#[test]
fn sr_006_clearing_threshold_at_100_kwh_either_way() {
    let s = wind_simplified();
    for (delta, reached) in
        [(dec!(99.999), false), (dec!(100), true), (dec!(-100), true), (dec!(-99.999), false)]
    {
        let mut theirs = theirs_of(&s);
        theirs.get_mut(1).unwrap().1 += delta;
        let c = compare(&s, &theirs).unwrap();
        assert_eq!(c.total_difference_kwh, delta);
        assert_eq!(c.clearing_threshold_reached(), reached, "{delta}");
        let text = c.to_string();
        let line = if reached {
            "Clearing threshold of 100 kWh per TR and measure reached: a counter-proposal is warranted (Rahmendokument 6.1.5, draft)"
        } else {
            "Clearing threshold of 100 kWh per TR and measure not reached: accept the values rather than start a clearing (Rahmendokument 6.1.5, draft)"
        };
        assert!(text.contains(line), "{text}");
    }
    assert_eq!(bilarem::settlement::CLEARING_THRESHOLD_KWH, dec!(100));
    let agreed = compare(&s, &theirs_of(&s)).unwrap();
    assert!(!agreed.clearing_threshold_reached());
    assert!(!agreed.to_string().contains("Clearing"));
}
