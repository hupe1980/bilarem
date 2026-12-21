//! Every error names its chapter where it has one, and states the text's remedy or that
//! the text offers none. Input conversion refuses what is not a number.

use bilarem::settlement::{Issue, IssueKind};
use bilarem::wind::bin::Bin;
use bilarem::{Chapter, Error, Method, input};
use jiff::civil::date;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn samples() -> Vec<Error> {
    vec![
        Error::TimeOutOfRange,
        Error::Negative { field: "rated_kw", value: dec!(-1) },
        Error::NotFinite { field: "kw" },
        Error::NotPositive { field: "minutes_per_sample" },
        Error::DuplicateBin { bin: Bin::from_index(10) },
        Error::NegativeBinFactor { bin: Bin::from_index(10), value: dec!(-0.5) },
        Error::ConflictingElections {
            effective_from: date(2027, 1, 1),
            methods: [Method::Exact, Method::Simplified],
        },
        Error::Overflow { chapter: Chapter::WIND_EXACT },
        Error::DivisionByZero { field: "G_VZ", chapter: Chapter::SOLAR_EXACT },
        Error::NoSamples,
        Error::BinUnderfilled { samples: 2, minutes: 20 },
        Error::LossFactorOutOfRange { value: dec!(1) },
        Error::BeforeBilarem { date: date(2026, 6, 30) },
        Error::ReimbursementNotInForce { date: date(2026, 12, 31) },
        Error::NotFirstOfMonth { date: date(2027, 3, 2) },
        Error::NotEffectiveDate { date: date(2027, 5, 1), next: date(2027, 7, 1) },
        Error::NoticeTooShort { effective_on: date(2027, 1, 1), earliest: date(2027, 4, 1) },
        Error::NoReturnToForecast,
        Error::NoWorkingDay { from: date(2027, 1, 1) },
        Error::NoWeights,
        Error::SubstituteBeforeDeadline { due: date(2027, 2, 4) },
        Error::WeatherDataLate { delivered_on: date(2027, 2, 5), due: date(2027, 2, 4) },
        Error::Rows {
            issues: vec![Issue {
                quarter: "2026-07-14T10:00Z".parse().unwrap(),
                kind: IssueKind::MissingRow,
            }],
        },
        Error::NotOneLocation { index: 1, reason: "it settles a different measure than settlement 0" },
    ]
}

#[test]
fn every_message_cites_and_closes_with_a_remedy_line() {
    for e in samples() {
        let msg = e.to_string();
        if let Some(ch) = e.chapter() {
            assert!(msg.contains(&ch.to_string()), "{msg}");
        }
        match e.remedy() {
            Some(r) => assert!(msg.contains(r), "{msg}"),
            None => assert!(msg.contains("no remedy"), "{msg}"),
        }
        assert!(!msg.ends_with(' '), "{msg}");
    }
}

#[test]
fn errors_are_std_errors() {
    fn is_error<E: std::error::Error + Send + Sync + 'static>() {}
    is_error::<Error>();
}

/// 006-instructions-and-inputs/SR-002: wind speeds through the same door as powers.
#[test]
fn input_conversion_rounds_once_and_refuses_non_finite() {
    assert_eq!(input::kw(1234.5678).unwrap(), dec!(1234.568));
    assert_eq!(input::kw(0.1 + 0.2).unwrap(), dec!(0.3));
    assert_eq!(input::kw(-0.0005).unwrap(), dec!(-0.001));
    assert_eq!(input::kw_per_m2(0.61895).unwrap(), dec!(0.619));
    assert_eq!(input::m_per_s(7.125).unwrap(), dec!(7.13));
    assert_eq!(input::m_per_s(0.1 + 0.2).unwrap(), dec!(0.3));
    assert_eq!(input::m_per_s(-0.0).unwrap().to_string(), "0", "no negative zero");
    assert_eq!(input::m_per_s(-0.004).unwrap(), Decimal::ZERO, "rounds to 0, not negative");
    assert!(matches!(input::m_per_s(-0.005), Err(Error::Negative { field: "speed_ms", .. })));
    assert!(matches!(input::m_per_s(f64::NAN), Err(Error::NotFinite { .. })));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(input::kw(bad), Err(Error::NotFinite { .. })));
    }
    assert!(input::kw(1e300).is_err());
    assert_eq!(input::kw(1e-30).unwrap(), Decimal::ZERO);
}
