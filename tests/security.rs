//! The acceptance scenarios of the security requirements, one test each
//! (001-settlement-rules/SR-001 … SR-006; SR-007 is cargo-deny in CI).

#![allow(
    clippy::disallowed_methods,
    reason = "SR-002 measures elapsed time; the library itself never reads the clock"
)]

use std::time::{Duration, Instant};

use bilarem::balancing::BalancingModel;
use bilarem::method::{self, Election, Facts, Metering};
use bilarem::{
    Binding, Chapter, Direction, Error, Measure, Method, PlantKind, QuarterHour, RuleSet, input, solar, wind,
};
use jiff::civil::date;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

/// 001-settlement-rules/SR-001: a tiny comparison irradiance overflows into an error, not a panic.
#[test]
fn sr_001_tiny_irradiance_is_an_overflow_error() {
    let err = solar::exact(&solar::ExactInputs {
        irradiance_kw_m2: dec!(1),
        reference: solar::Reference { actual_kw: dec!(10000000000), irradiance_kw_m2: Decimal::new(1, 28) },
        inverter_kw: dec!(1000),
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(0),
        rated_kw: dec!(1000),
    })
    .unwrap_err();
    assert!(matches!(err, Error::Overflow { chapter } if chapter == Chapter::SOLAR_EXACT), "{err}");
    assert!(err.to_string().contains("BilAReM 3.2.4.1"));
}

/// 001-settlement-rules/SR-002: five years of inadmissible candidates are rejected in time.
#[test]
fn sr_002_five_years_of_candidates_in_under_a_second() {
    let first: QuarterHour = "2021-07-01T00:00Z".parse().unwrap();
    let mut q = first;
    let candidates: Vec<_> = (0..175_296)
        .map(|_| {
            let c = wind::Candidate {
                quarter: q,
                actual_kw: dec!(1),
                theoretical_kw: dec!(1000),
                fully_measured: true,
                restriction: None,
            };
            q = q.next().unwrap();
            c
        })
        .collect();
    let m = Measure::new(q.start(), q.next().unwrap().start(), Direction::Negative).unwrap();
    let t = Instant::now();
    let err = wind::comparison_window(&candidates, &m, dec!(3000)).unwrap_err();
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert!(matches!(err, Error::NoComparisonWindow { .. }));
}

/// 001-settlement-rules/SR-003: out-of-domain inputs are refused, naming the field.
#[test]
fn sr_003_out_of_domain_inputs_are_refused() {
    let err = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(1000),
        correction: wind::Correction::Ratio { actual_kw: dec!(900), theoretical_kw: dec!(1000) },
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(0),
        rated_kw: dec!(-1),
    })
    .unwrap_err();
    assert!(matches!(err, Error::Negative { field: "rated_kw", .. }), "{err}");
    assert!(matches!(input::kw(f64::NAN), Err(Error::NotFinite { .. })));
    let err = "2026-09-14T12:07Z".parse::<QuarterHour>().unwrap_err();
    assert!(matches!(err, Error::MisalignedQuarterHour { .. }));
    assert!(err.to_string().contains("12:07"), "{err}");
}

/// 001-settlement-rules/SR-004: month and plant-factor band come from the instant alone.
#[test]
fn sr_004_the_instant_decides_month_and_band() {
    let a: QuarterHour = "2026-09-30T22:30Z".parse().unwrap();
    let b: QuarterHour = "2026-10-01T00:30+02:00".parse().unwrap();
    assert_eq!(a.berlin_date().month(), 10);
    assert_eq!(b.berlin_date().month(), 10);
    let q: QuarterHour = "2026-07-14T10:00Z".parse().unwrap();
    assert_eq!(q.utc_plus_one().hour(), 11);
    assert_eq!(solar::plant_factor(q), dec!(0.6189)); // the 09:00–15:00 band
}

fn grandfathered(kind: PlantKind, bin_agreed: bool) -> Facts {
    Facts {
        kind,
        model: BalancingModel::Forecast,
        metering: Metering::Since(date(2020, 1, 1)),
        flat_rate_at_publication: true,
        weather_measured_at_tr: false,
        wind_bin_factors_agreed: bin_agreed,
        exact_on_request: false,
    }
}

/// 001-settlement-rules/SR-005: inadmissible methods are refused with reason and alternative.
#[test]
fn sr_005_inadmissible_methods_are_refused() {
    let err =
        method::check(&grandfathered(PlantKind::WindOnshore, false), &[], Method::FlatRate, date(2029, 1, 1))
            .unwrap_err();
    let msg = err.to_string();
    assert_eq!(err.chapter(), Some(Chapter::METHODS), "{msg}");
    assert!(
        matches!(err, Error::MethodNotAdmissible { method: Method::FlatRate, alternative: Some(Method::Simplified), reason, .. }
            if reason.contains("31.12.2028") && reason.contains("3.2.1")),
        "{msg}"
    );
    assert!(msg.contains("simplified method (vereinfachte Spitzabrechnung) applies instead"), "{msg}");

    let late = Election::Annual { method: Method::WindBin, declared_on: date(2026, 12, 1) };
    assert_eq!(late.effective_from().unwrap(), date(2028, 1, 1));
    let facts = grandfathered(PlantKind::WindOffshore, true);
    let err = method::check(&facts, &[late], Method::WindBin, date(2027, 3, 1)).unwrap_err();
    assert!(
        matches!(err, Error::MethodMismatch { elected_from: Some(d), .. } if d == date(2028, 1, 1)),
        "{err}"
    );
    assert!(err.to_string().contains("takes effect on 2028-01-01"), "{err}");
}

/// 001-settlement-rules/SR-006: results and errors explain themselves.
#[test]
fn sr_006_results_and_errors_explain_themselves() {
    let r = wind::exact(&wind::ExactInputs {
        theoretical_kw: dec!(2000),
        correction: wind::Correction::Ratio { actual_kw: dec!(1800), theoretical_kw: dec!(1000) },
        market_kw: None,
        available_kw: None,
        limit_kw: dec!(400),
        rated_kw: dec!(3000),
    })
    .unwrap();
    assert_eq!(r.binding(), Binding::RatedCap);
    assert_eq!(r.rule_set(), RuleSet::BilAReM2026);
    assert_eq!(r.terms().len(), 1);

    let m = Measure::new(
        "2026-09-14T12:00Z".parse().unwrap(),
        "2026-09-14T13:00Z".parse().unwrap(),
        Direction::Negative,
    )
    .unwrap();
    let msg = wind::comparison_window(&[], &m, dec!(3000)).unwrap_err().to_string();
    assert!(msg.contains("BilAReM 3.2.2.1"), "{msg}");
    assert!(msg.contains("neighbouring TR"), "{msg}");
}
