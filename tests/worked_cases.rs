//! Worked cases: every test vector of mako-redispatch (M, B, F), grid-billing (G) and
//! metering's `grid::ausfallarbeit` (X), ported. Where bilarem follows the text instead of
//! those engines (CHANGELOG, "Where bilarem departs"; F1–F12 below), the test says so and why.

use bilarem::balancing::{self, AssignmentNotice, BalancingModel};
use bilarem::calendar::{MaKo, WorkingDays};
use bilarem::deadlines::{self, WeatherOrigin};
use bilarem::limit::Limit;
use bilarem::method::{self, Election, Facts, Metering, Reason};
use bilarem::overbuild::{self, Part};
use bilarem::split::{self, SplitKey};
use bilarem::wind::bin::{self, Bin, BinSource, BinStats, Factors, Sample, Sources};
use bilarem::wind::{self, CertifiedCurve, Correction, Side};
use bilarem::{
    Binding, Chapter, Direction, Error, Measure, Method, PlantKind, QuarterHour, Restriction, dispatchable,
    solar,
};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn qh(s: &str) -> QuarterHour {
    s.parse().unwrap()
}

fn measure(start: &str, end: &str) -> Measure {
    Measure::new(ts(start), ts(end), Direction::Negative).unwrap()
}

// ---------------------------------------------------------------------------------------
// Wind: comparison window (M1–M6)

/// mako's `vs`: a quarter hour `off` minutes after 2026-06-15 00:00 UTC, P_theo 1000 kW.
fn vs(off: i64, actual: Decimal, measured: bool, unrestricted: bool) -> wind::Candidate {
    let start = ts("2026-06-15T00:00Z").checked_add(jiff::SignedDuration::from_mins(off)).unwrap();
    wind::Candidate {
        quarter: QuarterHour::new(start).unwrap(),
        actual_kw: actual,
        theoretical_kw: dec!(1000),
        fully_measured: measured,
        restriction: if unrestricted { None } else { Some(Restriction::Redispatch) },
    }
}

fn run(offsets: [i64; 4], actual: Decimal) -> Vec<wind::Candidate> {
    offsets.iter().map(|&o| vs(o, actual, true, true)).collect()
}

#[test]
fn m1_the_nearest_admissible_run_wins() {
    let mut c = run([0, 15, 30, 45], dec!(900));
    c.extend(run([240, 255, 270, 285], dec!(800)));
    let w =
        wind::comparison_window(&c, &measure("2026-06-15T03:00Z", "2026-06-15T03:15Z"), dec!(1000)).unwrap();
    assert_eq!(w.side, Side::After);
    assert_eq!(w.actual_kw, dec!(800));
    assert_eq!(w.correction_factor().unwrap(), dec!(0.8));
}

#[test]
fn m2_an_equal_distance_resolves_to_the_run_before() {
    // mako used a zero-length measure; a measure has a quarter hour, so the after run
    // moves one quarter hour later to keep both distances at one hour.
    let mut c = run([0, 15, 30, 45], dec!(900));
    c.extend(run([195, 210, 225, 240], dec!(800)));
    let w =
        wind::comparison_window(&c, &measure("2026-06-15T02:00Z", "2026-06-15T02:15Z"), dec!(1000)).unwrap();
    assert_eq!(w.side, Side::Before);
    assert_eq!(w.actual_kw, dec!(900));
}

#[test]
fn m3_one_inadmissible_quarter_hour_disqualifies_the_run() {
    let m = measure("2026-06-15T03:00Z", "2026-06-15T03:15Z");
    for bad in [vs(30, dec!(900), false, true), vs(30, dec!(900), true, false), vs(30, dec!(99), true, true)]
    {
        let mut c = run([0, 15, 30, 45], dec!(900));
        c[2] = bad;
        let err = wind::comparison_window(&c, &m, dec!(1000)).unwrap_err();
        assert!(matches!(err, Error::NoComparisonWindow { .. }), "{err}");
    }
    // exactly 10 % is admissible
    assert!(wind::comparison_window(&run([0, 15, 30, 45], dec!(100)), &m, dec!(1000)).is_ok());
}

#[test]
fn m3_the_rejections_are_counted() {
    let m = measure("2026-06-15T03:00Z", "2026-06-15T03:15Z");
    let mut c = run([0, 15, 30, 45], dec!(900));
    c[0] = vs(0, dec!(900), false, true);
    c[1] = vs(15, dec!(900), true, false);
    c[2] = vs(30, dec!(99), true, true);
    let Error::NoComparisonWindow { rejections, .. } =
        wind::comparison_window(&c, &m, dec!(1000)).unwrap_err()
    else {
        panic!("expected NoComparisonWindow");
    };
    assert_eq!(rejections.considered, 4);
    assert_eq!(rejections.not_fully_measured, 1);
    assert_eq!(rejections.restricted, 1);
    assert_eq!(rejections.below_threshold, 1);
}

#[test]
fn m4_the_following_month_is_never_reached_into() {
    // Rewritten for Berlin months (F2): 30.06. 23:00 Berlin is 21:00 UTC; the run starts
    // on 1 July 00:00 Berlin (22:00 UTC).
    let m = measure("2026-06-30T21:00Z", "2026-06-30T21:15Z");
    let c = run([0, 15, 30, 45], dec!(900))
        .into_iter()
        .enumerate()
        .map(|(i, mut c)| {
            let mins = i64::try_from(i).unwrap() * 15;
            c.quarter =
                QuarterHour::new(ts("2026-06-30T22:00Z") + jiff::SignedDuration::from_mins(mins)).unwrap();
            c
        })
        .collect::<Vec<_>>();
    let err = wind::comparison_window(&c, &m, dec!(1000)).unwrap_err();
    let Error::NoComparisonWindow { rejections, .. } = err else { panic!("{err}") };
    assert_eq!(rejections.following_month, 4);
}

#[test]
fn m4_mako_instants_are_one_berlin_month_now() {
    // F2: mako read 2026-06-30 23:00 UTC as June; in Berlin it is 1 July 01:00, the
    // same month as the run, so the run is admissible.
    let m = measure("2026-06-30T23:00Z", "2026-06-30T23:45Z");
    let c: Vec<_> = ["2026-07-01T00:00Z", "2026-07-01T00:15Z", "2026-07-01T00:30Z", "2026-07-01T00:45Z"]
        .iter()
        .map(|s| wind::Candidate {
            quarter: qh(s),
            actual_kw: dec!(900),
            theoretical_kw: dec!(1000),
            fully_measured: true,
            restriction: None,
        })
        .collect();
    let w = wind::comparison_window(&c, &m, dec!(1000)).unwrap();
    assert_eq!(w.side, Side::After);
}

#[test]
fn f1_the_previous_month_is_admissible() {
    // F1: the text excludes only the month after; a run on 30 June before a measure on
    // 1 July (Berlin) qualifies.
    let m = measure("2026-07-01T00:00Z", "2026-07-01T00:15Z");
    let c: Vec<_> = ["2026-06-30T20:00Z", "2026-06-30T20:15Z", "2026-06-30T20:30Z", "2026-06-30T20:45Z"]
        .iter()
        .map(|s| wind::Candidate {
            quarter: qh(s),
            actual_kw: dec!(900),
            theoretical_kw: dec!(1000),
            fully_measured: true,
            restriction: None,
        })
        .collect();
    let w = wind::comparison_window(&c, &m, dec!(1000)).unwrap();
    assert_eq!(w.side, Side::Before);
    assert_eq!(w.quarters[0], qh("2026-06-30T20:00Z"));
}

#[test]
fn m5_a_gap_breaks_contiguity() {
    let c = run([0, 15, 45, 60], dec!(900));
    let err = wind::comparison_window(&c, &measure("2026-06-15T03:00Z", "2026-06-15T03:15Z"), dec!(1000));
    assert!(matches!(err, Err(Error::NoComparisonWindow { .. })));
}

#[test]
fn m6_the_after_side_is_measured_from_the_end() {
    let mut c = run([0, 15, 30, 45], dec!(900));
    c.extend(run([360, 375, 390, 405], dec!(800)));
    let w =
        wind::comparison_window(&c, &measure("2026-06-15T02:00Z", "2026-06-15T06:00Z"), dec!(1000)).unwrap();
    assert_eq!(w.side, Side::After);
    assert_eq!(w.actual_kw, dec!(800));
}

#[test]
fn quarter_hours_inside_the_measure_are_never_used() {
    let c = run([0, 15, 30, 45], dec!(900));
    let err = wind::comparison_window(&c, &measure("2026-06-15T00:00Z", "2026-06-15T01:00Z"), dec!(1000))
        .unwrap_err();
    let Error::NoComparisonWindow { rejections, .. } = err else { panic!("{err}") };
    assert_eq!(rejections.in_measure, 4);
}

#[test]
fn duplicate_quarter_hours_are_refused() {
    let mut c = run([0, 15, 30, 45], dec!(900));
    c.push(vs(15, dec!(800), true, true));
    let err = wind::comparison_window(&c, &measure("2026-06-15T03:00Z", "2026-06-15T03:15Z"), dec!(1000));
    assert!(matches!(err, Err(Error::DuplicateQuarterHour { .. })));
}

#[test]
fn p0_is_the_last_measured_unrestricted_quarter_hour() {
    let c = vec![
        vs(0, dec!(400), true, true),
        vs(15, dec!(480), true, true),
        vs(30, dec!(130), false, true),
        vs(45, dec!(90), true, false),
    ];
    let p0 = wind::last_unrestricted(&c, &measure("2026-06-15T01:00Z", "2026-06-15T01:15Z")).unwrap();
    assert_eq!(p0.actual_kw, dec!(480));
    assert_eq!(p0.quarter, qh("2026-06-15T00:15Z"));
    let err = wind::last_unrestricted(&c, &measure("2026-06-15T00:00Z", "2026-06-15T00:15Z")).unwrap_err();
    assert!(matches!(err, Error::NoLastUnrestricted { .. }));
    assert!(err.remedy().is_some());
}

// ---------------------------------------------------------------------------------------
// Solar: comparison day (M7–M10)

fn day_qh(day: Date, hour: i8, actual: Decimal, irradiance: Decimal, restricted: bool) -> solar::Candidate {
    let start = jiff::tz::TimeZone::UTC.to_timestamp(day.at(hour, 0, 0, 0)).unwrap();
    solar::Candidate {
        quarter: QuarterHour::new(start).unwrap(),
        actual_kw: actual,
        irradiance_kw_m2: irradiance,
        restriction: if restricted { Some(Restriction::MarketAdjustment) } else { None },
    }
}

#[test]
fn m7_the_comparison_day_is_the_nearest_day_without_a_measure() {
    let c = [
        day_qh(date(2026, 6, 12), 10, dec!(900), dec!(0.9), false),
        day_qh(date(2026, 6, 13), 10, dec!(800), dec!(0.8), false),
        day_qh(date(2026, 6, 16), 10, dec!(700), dec!(0.7), false),
    ];
    let m = measure("2026-06-14T10:00Z", "2026-06-14T10:15Z");
    let d = solar::comparison_day(&c, &m, &[date(2026, 6, 13)], dec!(1000)).unwrap();
    assert_eq!(d.date, date(2026, 6, 12));
    assert_eq!(d.side, Side::Before);
    assert_eq!(d.actual_kw, dec!(900));
    assert_eq!(d.irradiance_kw_m2, dec!(0.9));
}

#[test]
fn m8_dark_or_restricted_quarter_hours_are_left_out_of_the_means() {
    let d = date(2026, 6, 12);
    let c = [
        day_qh(d, 6, dec!(50), dec!(0.1), false),
        day_qh(d, 10, dec!(900), dec!(0.9), false),
        day_qh(d, 11, dec!(700), dec!(0.7), true),
        day_qh(d, 12, dec!(700), dec!(0.7), false),
    ];
    let m = measure("2026-06-14T10:00Z", "2026-06-14T10:15Z");
    let day = solar::comparison_day(&c, &m, &[], dec!(1000)).unwrap();
    assert_eq!(day.quarters.len(), 2);
    assert_eq!(day.actual_kw, dec!(800));
    assert_eq!(day.irradiance_kw_m2, dec!(0.8));
}

#[test]
fn f8_exactly_ten_percent_counts_in_the_means_but_does_not_qualify_a_day() {
    let d = date(2026, 6, 12);
    let m = measure("2026-06-14T10:00Z", "2026-06-14T10:15Z");
    // a day whose best quarter hour is exactly 10 % does not qualify ("mehr als 10 %")
    let only_ten = [day_qh(d, 10, dec!(100), dec!(0.1), false)];
    assert!(matches!(
        solar::comparison_day(&only_ten, &m, &[], dec!(1000)),
        Err(Error::NoComparisonDay { .. })
    ));
    // once qualified, a quarter hour at exactly 10 % enters the means ("mindestens 10 %")
    let c = [day_qh(d, 10, dec!(100), dec!(0.1), false), day_qh(d, 11, dec!(300), dec!(0.3), false)];
    let day = solar::comparison_day(&c, &m, &[], dec!(1000)).unwrap();
    assert_eq!(day.quarters.len(), 2);
    assert_eq!(day.actual_kw, dec!(200));
}

#[test]
fn m9_a_dark_day_is_stepped_over() {
    let c = [
        day_qh(date(2026, 6, 11), 10, dec!(900), dec!(0.9), false),
        day_qh(date(2026, 6, 13), 10, dec!(20), dec!(0.02), false),
    ];
    let m = measure("2026-06-14T10:00Z", "2026-06-14T10:15Z");
    assert_eq!(solar::comparison_day(&c, &m, &[], dec!(1000)).unwrap().date, date(2026, 6, 11));
}

#[test]
fn m10_the_comparison_day_stays_out_of_the_following_month() {
    let c = [day_qh(date(2026, 7, 1), 10, dec!(900), dec!(0.9), false)];
    let m = measure("2026-06-30T10:00Z", "2026-06-30T10:15Z");
    assert!(matches!(solar::comparison_day(&c, &m, &[], dec!(1000)), Err(Error::NoComparisonDay { .. })));
}

#[test]
fn f1_the_solar_comparison_day_may_lie_in_the_previous_month() {
    let c = [day_qh(date(2026, 6, 30), 10, dec!(900), dec!(0.9), false)];
    let m = measure("2026-07-01T10:00Z", "2026-07-01T10:15Z");
    let d = solar::comparison_day(&c, &m, &[], dec!(1000)).unwrap();
    assert_eq!(d.date, date(2026, 6, 30));
    assert_eq!(d.side, Side::Before);
}

// ---------------------------------------------------------------------------------------
// The limit (M11, M12, X1, X2)

#[test]
fn m11_x1_the_request_case_takes_min_going_up_and_max_coming_down() {
    let r = |a, i| Limit::Request { actual_kw: a, instructed_kw: i };
    assert_eq!(r(dec!(800), dec!(1000)).value_kw(Direction::Positive), dec!(800));
    assert_eq!(r(dec!(300), dec!(500)).value_kw(Direction::Negative), dec!(500));
    assert_eq!(r(dec!(80), dec!(300)).value_kw(Direction::Positive), dec!(80));
    assert_eq!(r(dec!(400), dec!(300)).value_kw(Direction::Positive), dec!(300));
    assert_eq!(r(dec!(420), dec!(300)).value_kw(Direction::Negative), dec!(420));
    assert_eq!(r(dec!(200), dec!(300)).value_kw(Direction::Negative), dec!(300));
}

#[test]
fn m12_x2_toleration_is_what_happened_and_the_profile_what_was_set() {
    for d in [Direction::Positive, Direction::Negative] {
        assert_eq!(Limit::Toleration { actual_kw: dec!(420) }.value_kw(d), dec!(420));
    }
    assert_eq!(Limit::ReferenceProfile { instructed_kw: dec!(500) }.value_kw(Direction::Negative), dec!(500));
}

// ---------------------------------------------------------------------------------------
// Wind exact (M13, M14, M20, X3, X4) and flat-rate (M15, X6)

fn wind_exact(
    theo: Decimal,
    kf: Correction,
    market: Option<Decimal>,
    available: Option<Decimal>,
    limit: Decimal,
    rated: Decimal,
) -> bilarem::Result<bilarem::QuarterResult> {
    wind::exact(&wind::ExactInputs {
        theoretical_kw: theo,
        correction: kf,
        market_kw: market,
        available_kw: available,
        limit_kw: limit,
        rated_kw: rated,
    })
}

const fn ratio(actual: Decimal, theoretical: Decimal) -> Correction {
    Correction::Ratio { actual_kw: actual, theoretical_kw: theoretical }
}

#[test]
fn m13_the_correction_factor_needs_a_positive_divisor() {
    let err = wind_exact(dec!(2000), ratio(dec!(900), dec!(0)), None, None, dec!(0), dec!(3000)).unwrap_err();
    assert!(matches!(err, Error::DivisionByZero { field: "P_VZ,theo", .. }), "{err}");
}

#[test]
fn m14_the_exact_method_and_the_rated_cap() {
    let r = wind_exact(dec!(2000), ratio(dec!(900), dec!(1000)), None, None, dec!(400), dec!(3000)).unwrap();
    assert_eq!(r.kwh(), dec!(350));
    assert_eq!(r.binding(), Binding::CorrectedTheoretical);
    let r = wind_exact(dec!(2000), ratio(dec!(1800), dec!(1000)), None, None, dec!(400), dec!(3000)).unwrap();
    assert_eq!(r.kwh(), dec!(650));
    assert_eq!(r.binding(), Binding::RatedCap);
    let r =
        wind_exact(dec!(2000), ratio(dec!(900), dec!(1000)), None, Some(dec!(1000)), dec!(400), dec!(3000))
            .unwrap();
    assert_eq!(r.kwh(), dec!(150));
    assert_eq!(r.binding(), Binding::Available);
    let r =
        wind_exact(dec!(2000), ratio(dec!(900), dec!(1000)), None, Some(dec!(1000)), dec!(2500), dec!(3000))
            .unwrap();
    assert_eq!(r.kwh(), dec!(0));
    assert!(r.clamped());
}

#[test]
fn x3_the_bounds_and_the_cap() {
    let w = ratio(dec!(1800), dec!(2000));
    let r = |m, a, l| wind_exact(dec!(2000), w, m, a, l, dec!(3000)).unwrap().kwh();
    assert_eq!(r(None, None, dec!(600)), dec!(300));
    assert_eq!(r(Some(dec!(1400)), Some(dec!(1600)), dec!(600)), dec!(200));
    assert_eq!(r(Some(dec!(1400)), Some(dec!(1000)), dec!(600)), dec!(100));
    assert_eq!(r(None, None, dec!(2500)), dec!(0));
    let over =
        wind_exact(dec!(2400), ratio(dec!(1500), dec!(1000)), None, None, dec!(600), dec!(3000)).unwrap();
    assert_eq!(over.kwh(), dec!(600));
    assert!(wind_exact(dec!(1), ratio(dec!(1), dec!(0)), None, None, dec!(0), dec!(3)).is_err());
}

#[test]
fn x4_f4_one_quotient_multiplied_first_then_one_rounding() {
    // F4: P_VZ,ist × P_theo ÷ P_VZ,theo = 1000 × 2000 ÷ 3000.
    let r = wind_exact(dec!(2000), ratio(dec!(1000), dec!(3000)), None, None, dec!(0), dec!(5000)).unwrap();
    assert_eq!(r.rounded_kwh(), dec!(166.667));
    // dividing first would carry KF's 28-digit truncation into the product
    let divide_first = (dec!(1000) / dec!(3000)) * dec!(2000) * dec!(0.25);
    assert_eq!(r.kwh(), dec!(2000000) / dec!(3000) * dec!(0.25));
    assert_ne!(r.kwh(), divide_first);
}

#[test]
fn m20_the_wind_bin_factor_composes_into_the_exact_formula() {
    let kf = bin::correction(dec!(0.95), dec!(0.97)).unwrap();
    assert_eq!(kf, dec!(0.9215));
    let r =
        wind_exact(dec!(1000), Correction::Bin { factor: kf }, None, None, dec!(121.5), dec!(5000)).unwrap();
    assert_eq!(r.kwh(), dec!(200));
    assert_eq!(r.chapter(), Chapter::WIND_BIN);
}

#[test]
fn m15_x6_the_flat_rate_takes_the_lowest_bound() {
    let f = |p0, inst, m, a, l| {
        wind::flat_rate(&wind::FlatRateInputs {
            last_unrestricted_kw: p0,
            installed_kw: inst,
            market_kw: m,
            available_kw: a,
            limit_kw: l,
        })
        .unwrap()
    };
    assert_eq!(f(dec!(1200), dec!(2000), None, None, dec!(200)).kwh(), dec!(250));
    let r = f(dec!(2500), dec!(2000), None, None, dec!(200));
    assert_eq!(r.kwh(), dec!(450));
    assert_eq!(r.binding(), Binding::Installed);
    assert_eq!(f(dec!(900), dec!(1000), None, None, dec!(300)).kwh(), dec!(150));
    assert_eq!(f(dec!(1200), dec!(1000), None, None, dec!(300)).kwh(), dec!(175));
    let r = f(dec!(900), dec!(1000), Some(dec!(600)), Some(dec!(700)), dec!(300));
    assert_eq!(r.kwh(), dec!(75));
    assert_eq!(r.binding(), Binding::Market);
    assert_eq!(f(dec!(300), dec!(1000), None, None, dec!(900)).kwh(), dec!(0));
}

// ---------------------------------------------------------------------------------------
// Wind-Bin (M16–M19)

#[test]
fn m16_bins_centre_on_half_metres_per_second() {
    let idx = |v| Bin::of(v).unwrap().index();
    assert_eq!(idx(dec!(0)), 0);
    assert_eq!(idx(dec!(7.6)), 15);
    assert_eq!(idx(dec!(7.74)), 15);
    assert_eq!(idx(dec!(7.75)), 16); // half away from zero
    assert_eq!(idx(dec!(7.8)), 16);
    assert_eq!(Bin::of(dec!(7.6)).unwrap().centre_ms(), dec!(7.5));
    assert!(Bin::of(dec!(-0.1)).is_err());
}

#[test]
fn m17_f7_a_bin_needs_three_pairs_and_thirty_minutes() {
    let err = bin::power_factor(&[dec!(900), dec!(950)], 10, dec!(1000)).unwrap_err();
    assert!(matches!(err, Error::BinUnderfilled { samples: 2, .. }), "{err}");
    assert_eq!(bin::power_factor(&[dec!(900), dec!(950), dec!(1000)], 10, dec!(1000)).unwrap(), dec!(0.95));
    assert_eq!(bin::power_factor(&[dec!(-10), dec!(-20), dec!(-30)], 10, dec!(1000)).unwrap(), dec!(0));
    // F7: three one-minute pairs are only three minutes of data
    let err = bin::power_factor(&[dec!(900), dec!(950), dec!(1000)], 1, dec!(1000)).unwrap_err();
    assert!(matches!(err, Error::BinUnderfilled { minutes: 3, .. }), "{err}");
    assert!(bin::power_factor(&[dec!(900); 30], 1, dec!(1000)).is_ok());
}

fn stats(bin: Bin, factor: Option<Decimal>) -> BinStats {
    BinStats { bin, samples: 3, minutes: 30, mean_speed_ms: bin.centre_ms(), mean_kw: dec!(0), factor }
}

fn curve() -> CertifiedCurve {
    CertifiedCurve::new(&[(dec!(3), dec!(0)), (dec!(12), dec!(3000))], dec!(3), dec!(25)).unwrap()
}

#[test]
fn m18_the_substitute_chain_keeps_its_order() {
    let b = Bin::of(dec!(7.5)).unwrap();
    let v = dec!(7.5);
    let c = curve();
    let one = |f| Factors::new([(b, f)]).unwrap();
    let none = Factors::default;
    let r = |month, previous_month, following_month, twelve_month_mean| {
        Sources { month, previous_month, following_month, twelve_month_mean }.resolve(v, &c).unwrap()
    };
    let (prev, next, mean) = (one(dec!(0.9)), one(dec!(0.8)), one(dec!(0.7)));
    let x = r(none(), prev.clone(), next.clone(), mean.clone());
    assert_eq!((x.factor, x.source), (dec!(0.9), BinSource::PreviousMonth));
    let x = r(none(), none(), next.clone(), mean.clone());
    assert_eq!((x.factor, x.source), (dec!(0.8), BinSource::FollowingMonth));
    let x = r(none(), none(), none(), mean.clone());
    assert_eq!((x.factor, x.source), (dec!(0.7), BinSource::TwelveMonthMean));
    let x = r(none(), none(), none(), none());
    assert_eq!((x.factor, x.source), (dec!(1), BinSource::Default));
    // an underfilled bin of the month falls through to the previous month
    let x = r(Factors::from_stats(&[stats(b, None)]).unwrap(), prev.clone(), none(), none());
    assert_eq!(x.source, BinSource::PreviousMonth);
    let x = r(one(dec!(0.95)), prev.clone(), next, mean);
    assert_eq!((x.factor, x.source), (dec!(0.95), BinSource::Month));
    // outside the certified curve the factor is 1
    let x = Sources { month: prev, ..Sources::default() }.resolve(dec!(30), &c).unwrap();
    assert_eq!((x.factor, x.source), (dec!(1), BinSource::OutsideCurve));
}

/// 010-unambiguous-inputs/SR-001: one factor ≥ 0 per bin, whatever the order.
#[test]
fn wind_bin_factors_are_unique_and_not_negative() {
    let ten = Bin::of(dec!(5)).unwrap();
    let eleven = Bin::from_index(11);
    for pair in [[dec!(0.8), dec!(1.2)], [dec!(1.2), dec!(0.8)], [dec!(0.8), dec!(0.8)]] {
        let err = Factors::new(pair.map(|f| (ten, f))).unwrap_err();
        assert_eq!(err, Error::DuplicateBin { bin: ten });
        let err = Factors::from_stats(&pair.map(|f| stats(ten, Some(f)))).unwrap_err();
        assert_eq!(err, Error::DuplicateBin { bin: ten });
    }
    // a list merged twice is refused even where only one entry is valid
    let err = Factors::from_stats(&[stats(ten, None), stats(eleven, None), stats(ten, Some(dec!(0.9)))]);
    assert_eq!(err.unwrap_err(), Error::DuplicateBin { bin: ten });
    let err = Factors::new([(eleven, dec!(1)), (ten, dec!(-0.5))]).unwrap_err();
    assert_eq!(err, Error::NegativeBinFactor { bin: ten, value: dec!(-0.5) });
    // zero, minus zero and factors above one are valid
    let f = Factors::new([(eleven, dec!(1.2)), (ten, dec!(0)), (Bin::from_index(0), dec!(-0.0))]).unwrap();
    assert_eq!(f.get(ten), Some(dec!(0)));
    assert_eq!(f.get(eleven), Some(dec!(1.2)));
    assert_eq!(f.iter().map(|(b, _)| b.index()).collect::<Vec<_>>(), [0, 10, 11]);
}

/// 010-unambiguous-inputs/SR-005: a sample of 0 minutes would leave every bin underfilled.
#[test]
fn wind_bin_statistics_need_a_sample_length() {
    let pairs = [Sample { speed_ms: dec!(7.5), kw: dec!(1400), valid: true }; 3];
    let err = bin::stats(&pairs, 0, &curve(), dec!(3000)).unwrap_err();
    assert_eq!(err, Error::NotPositive { field: "minutes_per_sample" });
    assert!(bin::stats(&pairs, 1, &curve(), dec!(3000)).unwrap()[0].factor.is_none());
    assert!(bin::stats(&pairs, 10, &curve(), dec!(3000)).unwrap()[0].factor.is_some());
}

/// 3.2.3.2: pairs outside fault-free operation or below 10 % of rated power are left out.
#[test]
fn wind_bin_statistics_leave_out_invalid_and_weak_pairs() {
    let pair = |kw, valid| Sample { speed_ms: dec!(7.5), kw, valid };
    let pairs = [
        pair(dec!(300), true), // exactly 10 %
        pair(dec!(1500), true),
        pair(dec!(1800), true),
        pair(dec!(1500), false),
        pair(dec!(299.9), true),
    ];
    let s = bin::stats(&pairs, 10, &curve(), dec!(3000)).unwrap();
    assert_eq!((s.len(), s[0].samples, s[0].minutes, s[0].mean_kw), (1, 3, 30, dec!(1200)));
    assert_eq!(s[0].factor, Some(dec!(0.8)));
    for outside in [dec!(0), dec!(1), dec!(-0.1), dec!(1.1)] {
        assert!(bin::correction(dec!(0.95), outside).is_err(), "{outside}");
    }
}

/// 3.2.3.2, "Mittelwert zwölf Monate vor dem relevanten Monat", by both readings.
#[test]
fn wind_bin_twelve_month_mean_by_factors_or_by_pairs() {
    let b = Bin::of(dec!(7.5)).unwrap(); // the curve gives 1500 kW at 7.5 m/s
    let month = |kw, n| vec![Sample { speed_ms: dec!(7.5), kw, valid: true }; n];
    let factors = |pairs: &[Sample]| {
        Factors::from_stats(&bin::stats(pairs, 10, &curve(), dec!(3000)).unwrap()).unwrap()
    };
    // Three pairs at 1200 kW in one month (0.8), nine at 1500 kW in another (1).
    let (short, long) = (month(dec!(1200), 3), month(dec!(1500), 9));
    let mut months: [Factors; 12] = Default::default();
    months[2] = factors(&short);
    months[7] = factors(&long);
    let mean = Factors::twelve_month_mean(&months).unwrap();
    assert_eq!(mean.get(b), Some(dec!(0.9)));
    assert_eq!(mean.get(Bin::from_index(16)), None);
    // (3 × 1200 + 9 × 1500) ÷ 12 = 1425 kW; ÷ 1500 kW = 0.95
    assert_eq!(factors(&[short, long].concat()).get(b), Some(dec!(0.95)));

    let of = |f| Factors::new([(b, f)]).unwrap();
    let mut months: [Factors; 12] = Default::default();
    (months[0], months[1], months[11]) = (of(dec!(0.8)), of(dec!(0.9)), of(dec!(1.0)));
    assert_eq!(Factors::twelve_month_mean(&months).unwrap().get(b), Some(dec!(0.9)));
    assert_eq!(Factors::twelve_month_mean(&Default::default()).unwrap(), Factors::default());
}

#[test]
fn m19_the_loss_factor_lies_in_the_open_unit_interval() {
    assert_eq!(bin::loss_factor(dec!(970), dec!(1000)).unwrap(), dec!(0.97));
    for fed_in in [dec!(1000), dec!(1100), dec!(0)] {
        assert!(matches!(bin::loss_factor(fed_in, dec!(1000)), Err(Error::LossFactorOutOfRange { .. })));
    }
    assert!(matches!(bin::loss_factor(dec!(1), dec!(0)), Err(Error::DivisionByZero { .. })));
}

#[test]
fn the_certified_curve_interpolates_linearly() {
    let c = curve();
    assert_eq!(c.theoretical_kw(dec!(7.5)).unwrap(), dec!(1500));
    assert_eq!(c.theoretical_kw(dec!(2.9)).unwrap(), dec!(0));
    assert_eq!(c.theoretical_kw(dec!(12)).unwrap(), dec!(3000));
    assert_eq!(c.theoretical_kw(dec!(20)).unwrap(), dec!(3000));
    assert_eq!(c.theoretical_kw(dec!(25.1)).unwrap(), dec!(0));
    // speeds are read to 0.1 m/s
    assert_eq!(c.theoretical_kw(dec!(7.54)).unwrap(), dec!(1500));
    assert!(CertifiedCurve::new(&[(dec!(5), dec!(1)), (dec!(4), dec!(2))], dec!(3), dec!(25)).is_err());
}

#[test]
fn the_two_averaging_readings_of_3_2_2_1_differ() {
    use bilarem::wind::Averaging;
    let c = curve();
    let speeds = [dec!(3), dec!(12)];
    assert_eq!(c.quarter_hour_kw(&speeds, Averaging::CurveAtMeanSpeed).unwrap(), dec!(1500));
    assert_eq!(c.quarter_hour_kw(&speeds, Averaging::MeanOfCurve).unwrap(), dec!(1500));
    let speeds = [dec!(10), dec!(20)];
    assert_eq!(c.quarter_hour_kw(&speeds, Averaging::CurveAtMeanSpeed).unwrap(), dec!(3000));
    assert_ne!(
        c.quarter_hour_kw(&speeds, Averaging::MeanOfCurve).unwrap(),
        c.quarter_hour_kw(&[dec!(5)], Averaging::MeanOfCurve).unwrap()
    );
}

// ---------------------------------------------------------------------------------------
// Solar (M21–M23, X5, X7, X10–X12)

fn solar_exact(
    actual: Decimal,
    g_vz: Decimal,
    g_i: Decimal,
    inverter: Decimal,
    limit: Decimal,
    rated: Decimal,
) -> bilarem::Result<bilarem::QuarterResult> {
    solar::exact(&solar::ExactInputs {
        irradiance_kw_m2: g_i,
        reference: solar::Reference { actual_kw: actual, irradiance_kw_m2: g_vz },
        inverter_kw: inverter,
        market_kw: None,
        available_kw: None,
        limit_kw: limit,
        rated_kw: rated,
    })
}

#[test]
fn m21_the_exact_method_scales_by_irradiance() {
    assert_eq!(
        solar_exact(dec!(800), dec!(0.4), dec!(0.6), dec!(1500), dec!(200), dec!(1400)).unwrap().kwh(),
        dec!(250)
    );
    let r = solar_exact(dec!(800), dec!(0.4), dec!(0.6), dec!(1000), dec!(200), dec!(1400)).unwrap();
    assert_eq!(r.kwh(), dec!(200));
    assert_eq!(r.binding(), Binding::Inverter);
    let err = solar_exact(dec!(800), dec!(0), dec!(0.6), dec!(1500), dec!(200), dec!(1400)).unwrap_err();
    assert!(matches!(err, Error::DivisionByZero { field: "G_VZ", .. }), "{err}");
}

#[test]
fn x5_the_inverter_and_the_rated_cap() {
    let r = |wr, rated| solar_exact(dec!(600), dec!(0.6), dec!(0.8), wr, dec!(200), rated).unwrap().kwh();
    assert_eq!(r(dec!(1000), dec!(1000)), dec!(150));
    assert_eq!(r(dec!(700), dec!(1000)), dec!(125));
    assert_eq!(r(dec!(1000), dec!(750)), dec!(137.5));
}

#[test]
fn m22_x10_x12_the_plant_factor_reads_utc_plus_one() {
    let af = |s: &str| solar::plant_factor(qh(s));
    // M22, written in UTC+1 there, in UTC here
    assert_eq!(af("2027-06-15T11:00Z"), dec!(0.6189));
    assert_eq!(af("2027-06-15T05:00Z"), dec!(0.2456));
    assert_eq!(af("2027-06-15T08:00Z"), dec!(0.6189));
    assert_eq!(af("2027-06-15T18:00Z"), dec!(0));
    assert_eq!(af("2027-01-15T11:00Z"), dec!(0.5030));
    assert_eq!(af("2027-01-15T08:15Z"), dec!(0.2796));
    assert_eq!(af("2027-01-15T15:30Z"), dec!(0.2796));
    assert_eq!(af("2027-01-15T15:45Z"), dec!(0));
    assert_eq!(af("2027-03-01T11:00Z"), dec!(0.6189));
    assert_eq!(af("2027-11-01T11:00Z"), dec!(0.5030));
    // X10
    assert_eq!(af("2026-06-15T05:00Z"), dec!(0.2456));
    assert_eq!(af("2026-06-15T08:00Z"), dec!(0.6189));
    assert_eq!(af("2026-06-15T14:00Z"), dec!(0.2456));
    assert_eq!(af("2026-06-15T18:00Z"), dec!(0));
    assert_eq!(af("2026-06-15T04:45Z"), dec!(0));
    assert_eq!(af("2026-01-15T08:00Z"), dec!(0.2796));
    assert_eq!(af("2026-01-15T09:00Z"), dec!(0.5030));
    assert_eq!(af("2026-01-15T13:00Z"), dec!(0.2796));
    assert_eq!(af("2026-01-15T15:30Z"), dec!(0.2796));
    assert_eq!(af("2026-01-15T15:45Z"), dec!(0));
    // X11: the table is MEZ, not Berlin summer time
    assert_eq!(af("2026-06-15T06:30Z"), dec!(0.2456));
    assert_eq!(af("2026-06-15T08:30Z"), dec!(0.6189));
    // X12: seasons switch on 1 March and 1 November in UTC+1
    assert_eq!(af("2026-02-28T09:00Z"), dec!(0.5030));
    assert_eq!(af("2026-03-01T09:00Z"), dec!(0.6189));
    assert_eq!(af("2026-11-01T09:00Z"), dec!(0.5030));
    assert_eq!(af("2028-02-29T09:00Z"), dec!(0.5030));
    // 28.02. 23:00 UTC is 1 March 00:00 in UTC+1: summer, but night
    assert_eq!(af("2026-02-28T23:00Z"), dec!(0));
}

#[test]
fn m23_x7_the_flat_rate_is_the_plant_factor_bounded_by_the_inverter() {
    let f = |q: &str, wr, l| {
        solar::flat_rate(&solar::FlatRateInputs {
            quarter: qh(q),
            installed_kw: dec!(1000),
            inverter_kw: wr,
            market_kw: None,
            available_kw: None,
            limit_kw: l,
        })
        .unwrap()
    };
    assert_eq!(f("2027-06-15T11:00Z", dec!(600), dec!(100)).kwh(), dec!(125));
    let r = f("2026-06-15T11:00Z", dec!(700), dec!(100));
    assert_eq!(r.kwh(), dec!(129.725));
    assert_eq!(r.binding(), Binding::PlantFactor);
    assert_eq!(f("2026-06-15T11:00Z", dec!(500), dec!(100)).kwh(), dec!(100));
}

// ---------------------------------------------------------------------------------------
// Non-fluctuating (M24, M25, X8, X9)

#[test]
fn m24_x9_the_exact_method_signs_by_direction() {
    let e = |d, p, l| dispatchable::exact(p, l, d).unwrap().kwh();
    assert_eq!(e(Direction::Negative, dec!(1000), dec!(400)), dec!(150));
    assert_eq!(e(Direction::Positive, dec!(400), dec!(1000)), dec!(-150));
    assert_eq!(e(Direction::Positive, dec!(1000), dec!(400)), dec!(0));
    assert_eq!(e(Direction::Negative, dec!(400), dec!(1000)), dec!(0));
    assert_eq!(e(Direction::Positive, dec!(200), dec!(600)), dec!(-100));
    assert_eq!(e(Direction::Negative, dec!(600), dec!(200)), dec!(100));
    let err = dispatchable::exact(Decimal::MAX, Decimal::MIN, Direction::Negative).unwrap_err();
    assert!(matches!(err, Error::Overflow { .. }), "{err}");
}

#[test]
fn m25_x8_the_flat_rate_moves_the_available_power_with_the_direction() {
    let f = |d, p0, a, l| dispatchable::flat_rate(p0, a, l, d).unwrap();
    assert_eq!(f(Direction::Negative, dec!(1200), Some(dec!(1100)), dec!(300)).kwh(), dec!(200));
    let r = f(Direction::Positive, dec!(400), Some(dec!(800)), dec!(1000));
    assert_eq!(r.kwh(), dec!(-100));
    assert_eq!(r.binding(), Binding::LastUnrestricted);
    assert_eq!(f(Direction::Negative, dec!(1200), None, dec!(300)).kwh(), dec!(225));
    assert_eq!(f(Direction::Negative, dec!(900), Some(dec!(600)), dec!(300)).kwh(), dec!(75));
    assert_eq!(f(Direction::Positive, dec!(900), Some(dec!(600)), dec!(1500)).kwh(), dec!(0));
    assert_eq!(f(Direction::Positive, dec!(300), None, dec!(900)).kwh(), dec!(-150));
}

// ---------------------------------------------------------------------------------------
// Overbuild (M26–M28) and split (M29)

fn part(lost: Decimal, installed: Decimal) -> Part {
    Part { lost_kwh: lost, installed_kw: installed }
}

#[test]
fn m26_no_cut_below_the_cap() {
    let c = overbuild::cap(&[part(dec!(100), dec!(2000)), part(dec!(50), dec!(1000))], dec!(1000), dec!(50))
        .unwrap();
    assert_eq!(c.parts, [dec!(100), dec!(50)]);
    assert_eq!(c.excess_kwh, dec!(0));
}

#[test]
fn m27_the_cut_is_pro_rata_by_installed_capacity() {
    let c = overbuild::cap(&[part(dec!(100), dec!(2000)), part(dec!(50), dec!(1000))], dec!(400), dec!(10))
        .unwrap();
    assert_eq!(c.parts, [dec!(60), dec!(30)]);
    assert_eq!(c.cap_kwh, dec!(90));
    assert_eq!(c.excess_kwh, dec!(60));
}

#[test]
fn m28_a_part_clamped_at_zero_passes_its_share_on() {
    let c = overbuild::cap(&[part(dec!(10), dec!(3000)), part(dec!(200), dec!(1000))], dec!(400), dec!(0))
        .unwrap();
    assert_eq!(c.parts, [dec!(0), dec!(100)]);
    assert_eq!(c.parts.iter().sum::<Decimal>(), dec!(100));
}

#[test]
fn the_overbuild_cap_conserves_with_thirds() {
    let c = overbuild::cap(
        &[part(dec!(100), dec!(1)), part(dec!(100), dec!(1)), part(dec!(100), dec!(1))],
        dec!(400),
        dec!(0),
    )
    .unwrap();
    assert_eq!(c.parts.iter().sum::<Decimal>(), dec!(100));
    assert!(overbuild::cap(&[part(dec!(1), dec!(1))], dec!(-1), dec!(0)).is_err());
}

#[test]
fn m29_f5_the_split_names_its_key_and_conserves() {
    let s = split::pro_rata(dec!(900), SplitKey::InstalledCapacity, &[dec!(2000), dec!(1000)]).unwrap();
    assert_eq!(s.parts, [dec!(600), dec!(300)]);
    assert_eq!(s.key, SplitKey::InstalledCapacity);
    let s = split::pro_rata(dec!(100), SplitKey::ReferenceYield, &[dec!(1), dec!(1), dec!(1)]).unwrap();
    assert_eq!(s.parts.iter().sum::<Decimal>(), dec!(100));
    assert!(matches!(split::pro_rata(dec!(900), SplitKey::SiteYield, &[]), Err(Error::NoWeights)));
}

// ---------------------------------------------------------------------------------------
// Balancing and methods (B1–B11, F3, G1)

fn notice(given: Date, effective: Date) -> AssignmentNotice {
    AssignmentNotice { current: BalancingModel::Forecast, given_on: given, effective_on: effective }
}

#[test]
fn b1_migration_needs_a_quarter_start() {
    let err = notice(date(2026, 8, 1), date(2027, 5, 1)).validate().unwrap_err();
    assert!(matches!(err, Error::NotEffectiveDate { next, .. } if next == date(2027, 7, 1)), "{err}");
}

#[test]
fn b2_migration_needs_six_months_notice() {
    let err = notice(date(2026, 8, 15), date(2027, 1, 1)).validate().unwrap_err();
    assert!(matches!(err, Error::NoticeTooShort { earliest, .. } if earliest == date(2027, 4, 1)), "{err}");
    assert!(notice(date(2026, 8, 15), date(2027, 4, 1)).validate().is_ok());
}

#[test]
fn b3_migration_is_one_way() {
    let n = AssignmentNotice {
        current: BalancingModel::PlannedValue,
        given_on: date(2026, 8, 1),
        effective_on: date(2027, 4, 1),
    };
    assert!(matches!(n.validate(), Err(Error::NoReturnToForecast)));
}

#[test]
fn f3_only_the_four_quarter_days_are_effective_dates() {
    for d in [date(2027, 1, 1), date(2027, 4, 1), date(2027, 7, 1), date(2027, 10, 1)] {
        assert!(balancing::is_effective_date(d));
    }
    for d in [date(2027, 1, 2), date(2027, 2, 1), date(2027, 6, 1), date(2027, 12, 31)] {
        assert!(!balancing::is_effective_date(d));
    }
    assert_eq!(balancing::next_effective_date(date(2027, 12, 31)).unwrap(), date(2028, 1, 1));
}

#[test]
fn g1_the_financial_correction_is_signed() {
    assert_eq!(balancing::financial_correction(dec!(1200), dec!(1000), dec!(80)).unwrap(), dec!(16));
    assert_eq!(balancing::financial_correction(dec!(800), dec!(1000), dec!(80)).unwrap(), dec!(-16));
    assert_eq!(balancing::financial_correction(dec!(1200), dec!(1000), dec!(-50)).unwrap(), dec!(-10));
}

/// 011-bk8-final-text/SR-003: the reimbursement in the forecast model (BK8-26-001-A 2.2,
/// 2.3, 2.4, 2.6), dated by Tz. 6.
#[test]
fn g2_the_reimbursement_is_the_mixed_price_plus_overhead_signed_and_dated() {
    let q = |s: &str| -> QuarterHour { s.parse().unwrap() };
    let prices = |id_aep, rebap| balancing::Prices { id_aep_eur_mwh: id_aep, rebap_eur_mwh: rebap };
    // 72.5 % × 80 + 27.5 % × 120 = 58 + 33 = 91; (91 + 1.35) × 1 MWh
    assert_eq!(prices(dec!(80), dec!(120)).mixed_eur_mwh().unwrap(), dec!(91));
    let in_force = q("2027-01-01T00:00+01:00");
    assert_eq!(
        balancing::reimbursement(in_force, dec!(1000), prices(dec!(80), dec!(120))).unwrap(),
        dec!(92.35)
    );
    // Negative prices: the plant operator pays (2.4). −145 − 27.5 + 1.35
    assert_eq!(
        balancing::reimbursement(in_force, dec!(1000), prices(dec!(-200), dec!(-100))).unwrap(),
        dec!(-171.15)
    );
    // The overhead alone where the mixed price is zero; nothing without lost energy.
    assert_eq!(balancing::reimbursement(in_force, dec!(400), prices(dec!(0), dec!(0))).unwrap(), dec!(0.54));
    assert_eq!(balancing::reimbursement(in_force, dec!(0), prices(dec!(80), dec!(120))).unwrap(), dec!(0));
    // In force from 01.01.2027 (Tz. 6) to 31.12.2031, Berlin days.
    for (at, day) in
        [("2026-12-31T23:45+01:00", date(2026, 12, 31)), ("2032-01-01T00:00+01:00", date(2032, 1, 1))]
    {
        let err = balancing::reimbursement(q(at), dec!(1000), prices(dec!(80), dec!(120))).unwrap_err();
        assert_eq!(err, Error::ReimbursementNotInForce { date: day });
        assert_eq!(err.chapter(), Some(Chapter::REIMBURSEMENT));
        assert!(err.to_string().contains("(BK8-26-001-A 2)"), "{err}");
    }
    assert!(balancing::reimbursement(q("2031-12-31T23:45+01:00"), dec!(1), prices(dec!(1), dec!(1))).is_ok());
}

const METERED: Metering = Metering::Since(Date::constant(2020, 1, 1));

fn facts(kind: PlantKind, model: BalancingModel, grandfathered: bool, metering: Metering) -> Facts {
    Facts {
        kind,
        model,
        metering,
        flat_rate_at_publication: grandfathered,
        weather_measured_at_tr: false,
        wind_bin_factors_agreed: false,
        exact_on_request: false,
    }
}

fn applies(f: &Facts, e: &[Election], day: Date) -> Method {
    method::applicable(f, e, day).unwrap().method
}

use BalancingModel::{Forecast, PlannedValue};
use PlantKind::{NonFluctuating, WindOnshore};

#[test]
fn b4_the_flat_rate_end_reads_fluctuation_and_metering() {
    let fl = facts(WindOnshore, Forecast, true, METERED);
    assert_eq!(applies(&fl, &[], date(2028, 12, 31)), Method::FlatRate);
    assert!(method::check(&fl, &[], Method::FlatRate, date(2029, 1, 1)).is_err());
    let kv = facts(NonFluctuating, Forecast, true, METERED);
    assert_eq!(applies(&kv, &[], date(2029, 1, 1)), Method::FlatRate);
    let unmetered = facts(WindOnshore, Forecast, false, Metering::None);
    let a = method::applicable(&unmetered, &[], date(2031, 6, 1)).unwrap();
    assert_eq!((a.method, a.reason), (Method::FlatRate, Reason::NoQuarterHourMetering));
    assert!(method::check(&unmetered, &[], Method::Simplified, date(2031, 6, 1)).is_err());
}

#[test]
fn b5_the_flat_rate_is_closed_to_new_and_planned_value_trs() {
    assert!(
        method::check(&facts(WindOnshore, Forecast, false, METERED), &[], Method::FlatRate, date(2027, 1, 1))
            .is_err()
    );
    assert!(
        method::check(
            &facts(WindOnshore, PlannedValue, true, METERED),
            &[],
            Method::FlatRate,
            date(2027, 1, 1)
        )
        .is_err()
    );
    let conv = facts(NonFluctuating, PlannedValue, false, METERED);
    assert!(method::check(&conv, &[], Method::Simplified, date(2027, 1, 1)).is_err());
    assert_eq!(applies(&conv, &[], date(2027, 1, 1)), Method::Exact);
    let err =
        method::applicable(&facts(WindOnshore, PlannedValue, false, Metering::None), &[], date(2027, 1, 1))
            .unwrap_err();
    assert!(matches!(err, Error::NoMethod { .. }), "{err}");
}

#[test]
fn b6_the_2029_default_reads_the_election_deadline() {
    let gf = facts(WindOnshore, Forecast, true, METERED);
    assert_eq!(applies(&gf, &[], date(2028, 12, 31)), Method::FlatRate);
    assert_eq!(applies(&gf, &[], date(2029, 1, 1)), Method::Simplified);
    let in_time = [Election::Annual { method: Method::Exact, declared_on: date(2028, 11, 30) }];
    assert_eq!(applies(&gf, &in_time, date(2029, 1, 1)), Method::Exact);
    assert_eq!(applies(&gf, &in_time, date(2028, 12, 31)), Method::FlatRate);
    let late = Election::Annual { method: Method::Exact, declared_on: date(2028, 12, 1) };
    assert_eq!(late.effective_from().unwrap(), date(2030, 1, 1));
    assert_eq!(applies(&gf, &[late], date(2029, 1, 1)), Method::Simplified);
    assert_eq!(applies(&gf, &[late], date(2030, 1, 1)), Method::Exact);
    let flat = [Election::Annual { method: Method::FlatRate, declared_on: date(2028, 6, 1) }];
    let err = method::applicable(&gf, &flat, date(2029, 1, 1)).unwrap_err();
    assert!(matches!(err, Error::MethodNotAdmissible { method: Method::FlatRate, .. }), "{err}");
}

#[test]
fn b7_the_metering_switch_takes_three_months_to_the_next_new_year() {
    assert_eq!(method::flat_rate_switch_end(date(2029, 10, 1)).unwrap(), date(2029, 12, 31));
    assert_eq!(method::flat_rate_switch_end(date(2029, 10, 2)).unwrap(), date(2030, 12, 31));
    let ne = facts(WindOnshore, Forecast, false, Metering::Since(date(2029, 10, 15)));
    assert_eq!(applies(&ne, &[], date(2030, 12, 31)), Method::FlatRate);
    assert_eq!(applies(&ne, &[], date(2031, 1, 1)), Method::Simplified);
    let e = [Election::Annual { method: Method::Exact, declared_on: date(2030, 11, 30) }];
    assert_eq!(applies(&ne, &e, date(2031, 1, 1)), Method::Exact);
}

#[test]
fn b8_measured_weather_at_the_tr_closes_the_simplified_method() {
    let mut m = facts(WindOnshore, Forecast, false, METERED);
    m.weather_measured_at_tr = true;
    let day = date(2027, 6, 1);
    assert!(method::check(&m, &[], Method::Simplified, day).is_err());
    assert!(matches!(method::applicable(&m, &[], day), Err(Error::NoMethod { .. })));
    let initial = [Election::Initial { method: Method::Exact, from: date(2027, 1, 1) }];
    assert_eq!(applies(&m, &initial, day), Method::Exact);
    assert!(method::check(&m, &initial, Method::Exact, day).is_ok());
    m.flat_rate_at_publication = true;
    assert_eq!(applies(&m, &[], day), Method::FlatRate);
}

#[test]
fn b9_chapter_3_applies_from_1_july_2026() {
    let m = facts(NonFluctuating, Forecast, false, METERED);
    assert_eq!(applies(&m, &[], date(2026, 7, 1)), Method::FlatRate);
    assert!(matches!(method::applicable(&m, &[], date(2026, 6, 30)), Err(Error::BeforeBilarem { .. })));
}

#[test]
fn b10_an_initial_assignment_starts_on_a_first() {
    assert_eq!(
        Election::Initial { method: Method::Exact, from: date(2027, 3, 1) }.effective_from().unwrap(),
        date(2027, 3, 1)
    );
    assert!(matches!(
        Election::Initial { method: Method::Exact, from: date(2027, 3, 2) }.effective_from(),
        Err(Error::NotFirstOfMonth { .. })
    ));
}

/// 3.3: exact in the planned-value model, flat-rate in the forecast model unless the grid
/// operator assigned exact on request.
#[test]
fn non_fluctuating_plants_follow_their_balancing_model() {
    let on = date(2027, 3, 1);
    let planned = facts(NonFluctuating, PlannedValue, false, METERED);
    let forecast = facts(NonFluctuating, Forecast, false, METERED);
    let requested = Facts { exact_on_request: true, ..forecast };
    let a = method::applicable(&requested, &[], on).unwrap();
    assert_eq!((a.method, a.reason), (Method::Exact, Reason::ExactOnRequest));

    let elect = |m| [Election::Annual { method: m, declared_on: date(2026, 11, 2) }];
    for (f, m, admitted) in [
        (planned, Method::Exact, true),
        (planned, Method::FlatRate, false),
        (forecast, Method::Exact, false),
        (forecast, Method::FlatRate, true),
        (requested, Method::Exact, true),
        (requested, Method::FlatRate, true),
        (requested, Method::Simplified, false),
    ] {
        assert_eq!(method::applicable(&f, &elect(m), on).is_ok(), admitted, "{:?} {m}", f.model);
    }
}

#[test]
fn check_names_an_election_only_if_it_is_still_to_take_effect() {
    let pending = facts(WindOnshore, Forecast, false, Metering::None);
    let e = [Election::Annual { method: Method::Exact, declared_on: date(2026, 11, 2) }];
    for (on, expected) in [(date(2026, 12, 31), Some(date(2027, 1, 1))), (date(2027, 1, 1), None)] {
        let Err(Error::MethodMismatch { elected_from, .. }) = method::check(&pending, &e, Method::Exact, on)
        else {
            panic!("expected a mismatch on {on}");
        };
        assert_eq!(elected_from, expected);
    }
    // Wind-Bin onshore is closed for being onshore, agreed factors or not
    let onshore = Facts { wind_bin_factors_agreed: true, ..facts(WindOnshore, Forecast, false, METERED) };
    let err = method::check(&onshore, &[], Method::WindBin, date(2027, 1, 1)).unwrap_err();
    assert!(matches!(err, Error::MethodNotAdmissible { reason, .. } if reason.contains("offshore")), "{err}");
}

/// 010-unambiguous-inputs/SR-004: the order of the list is not a declaration.
#[test]
fn elections_for_one_day_must_name_one_method() {
    let annual = |method, month, day| Election::Annual { method, declared_on: date(2026, month, day) };
    let exact = annual(Method::Exact, 11, 2);
    let simplified = annual(Method::Simplified, 11, 20);
    let flat = Election::Initial { method: Method::FlatRate, from: date(2027, 1, 1) };
    let on = date(2027, 3, 1);
    let conflict = Error::ConflictingElections {
        effective_from: date(2027, 1, 1),
        methods: [Method::Exact, Method::Simplified],
    };
    let f = facts(WindOnshore, Forecast, false, METERED);
    for list in [
        vec![exact, simplified],
        vec![simplified, exact],
        vec![flat, simplified, exact],
        vec![exact, flat, simplified],
    ] {
        assert_eq!(method::applicable(&f, &list, on).unwrap_err(), conflict);
        assert_eq!(method::check(&f, &list, Method::Exact, on).unwrap_err(), conflict);
    }
    // the same method twice is no conflict
    assert_eq!(applies(&f, &[exact, annual(Method::Exact, 11, 20)], on), Method::Exact);
    // a later election ends the conflict, and one not yet in force does not matter
    let next = Election::Annual { method: Method::Simplified, declared_on: date(2027, 11, 2) };
    assert_eq!(applies(&f, &[exact, next, simplified], date(2028, 1, 1)), Method::Simplified);
    assert_eq!(method::applicable(&f, &[exact, next, simplified], on).unwrap_err(), conflict);
    assert_eq!(applies(&f, &[exact, next], on), Method::Exact);
    // Wind-Bin for one day as annual and as initial: the annual one admits it
    let mut off = facts(PlantKind::WindOffshore, Forecast, false, METERED);
    off.wind_bin_factors_agreed = true;
    let initial = Election::Initial { method: Method::WindBin, from: date(2027, 1, 1) };
    let yearly = annual(Method::WindBin, 11, 30);
    assert_eq!(applies(&off, &[initial, yearly], on), Method::WindBin);
    assert_eq!(applies(&off, &[yearly, initial], on), Method::WindBin);
}

#[test]
fn f6_offshore_wind_bin_needs_the_election() {
    let mut off = facts(PlantKind::WindOffshore, Forecast, false, METERED);
    let e = [Election::Annual { method: Method::WindBin, declared_on: date(2026, 11, 30) }];
    assert!(method::applicable(&off, &e, date(2027, 2, 1)).is_err());
    off.wind_bin_factors_agreed = true;
    assert_eq!(applies(&off, &e, date(2027, 2, 1)), Method::WindBin);
    // Wind-Bin is a yearly election; an initial assignment cannot carry it
    let initial = [Election::Initial { method: Method::WindBin, from: date(2027, 1, 1) }];
    assert!(method::applicable(&off, &initial, date(2027, 2, 1)).is_err());
    let onshore = facts(WindOnshore, Forecast, false, METERED);
    assert!(method::check(&onshore, &e, Method::WindBin, date(2027, 2, 1)).is_err());
}

// ---------------------------------------------------------------------------------------
// Deadlines (B11, B12, F1, F2, F4)

#[test]
fn b11_f1_the_reconciliation_closes_at_the_end_of_the_third_month() {
    let m = measure("2026-01-20T10:00Z", "2026-01-20T10:15Z");
    assert!(deadlines::reconciliation_open(&m, date(2026, 4, 30)).unwrap());
    assert!(!deadlines::reconciliation_open(&m, date(2026, 5, 1)).unwrap());
    let ends = |s: &str, e: &str| deadlines::reconciliation_ends(&measure(s, e)).unwrap();
    assert_eq!(ends("2026-01-14T10:00Z", "2026-01-14T10:15Z"), date(2026, 4, 30));
    assert_eq!(ends("2026-01-31T10:00Z", "2026-01-31T10:15Z"), date(2026, 4, 30));
    assert_eq!(ends("2027-11-30T10:00Z", "2027-11-30T10:15Z"), date(2028, 2, 29));
    // F2: 31.01. 23:00 UTC is 1 February in Berlin
    assert_eq!(ends("2026-01-31T23:00Z", "2026-01-31T23:15Z"), date(2026, 5, 31));
}

#[test]
fn b12_late_information_moves_the_new_sr_deadline() {
    let c = date(2027, 3, 15);
    assert_eq!(deadlines::new_sr_notice_due(c, date(2027, 1, 4), &MaKo).unwrap(), date(2027, 3, 5));
    assert_eq!(MaKo.sub_working_days(c, 10).unwrap(), date(2027, 2, 26));
    assert_eq!(deadlines::new_sr_notice_due(c, date(2027, 3, 13), &MaKo).unwrap(), date(2027, 3, 19));
}

#[test]
fn f2_weather_data_hand_over_after_the_fourth_working_day() {
    let day = date(2027, 1, 15);
    assert_eq!(deadlines::weather_data_due(day, &MaKo).unwrap(), date(2027, 2, 4));
    let today = date(2027, 2, 10);
    assert!(
        deadlines::weather_data(
            WeatherOrigin::Operator { delivered_on: date(2027, 2, 4) },
            day,
            today,
            &MaKo
        )
        .is_ok()
    );
    assert!(matches!(
        deadlines::weather_data(
            WeatherOrigin::Operator { delivered_on: date(2027, 2, 5) },
            day,
            today,
            &MaKo
        ),
        Err(Error::WeatherDataLate { .. })
    ));
    assert!(deadlines::weather_data(WeatherOrigin::Substitute, day, today, &MaKo).is_ok());
    assert!(matches!(
        deadlines::weather_data(WeatherOrigin::Substitute, day, date(2027, 2, 4), &MaKo),
        Err(Error::SubstituteBeforeDeadline { .. })
    ));
}

#[test]
fn f4_x16_constants() {
    assert_eq!(deadlines::FORECAST_PRE_INFORMATION, jiff::SignedDuration::from_mins(30));
    assert_eq!(method::FLAT_RATE_UNTIL, date(2028, 12, 31));
    assert_eq!(balancing::FORECAST_MODEL_UNTIL, date(2031, 12, 31));
    assert_eq!(bilarem::RuleSet::BilAReM2026.applies_from(), date(2026, 7, 1));
}

// ---------------------------------------------------------------------------------------
// Time (X13)

#[test]
fn x13_a_quarter_hour_starts_on_a_quarter_hour() {
    assert!(QuarterHour::new(ts("2026-06-15T08:45Z")).is_ok());
    assert!(matches!(QuarterHour::new(ts("2026-06-15T08:50Z")), Err(Error::MisalignedQuarterHour { .. })));
    assert!(QuarterHour::new(ts("2026-06-15T08:45:01Z")).is_err());
    assert!(QuarterHour::new(ts("2026-06-15T10:45+02:00")).is_ok());
    assert_eq!(QuarterHour::containing(ts("2026-06-15T08:50Z")).unwrap(), qh("2026-06-15T08:45Z"));
    assert_eq!(qh("2026-09-30T22:30Z").to_string(), "2026-10-01 00:30+02:00");
    assert_eq!(qh("2026-12-01T08:00Z").to_string(), "2026-12-01 09:00+01:00");
}

// ---------------------------------------------------------------------------------------
// Results explain themselves (VI)

#[test]
fn errors_name_the_chapter_and_the_remedy() {
    let err = wind_exact(dec!(2000), ratio(dec!(900), dec!(0)), None, None, dec!(0), dec!(3000)).unwrap_err();
    assert_eq!(err.chapter(), Some(Chapter::WIND_EXACT));
    let msg = err.to_string();
    assert!(msg.contains("BilAReM 3.2.2.1"), "{msg}");
    assert!(msg.contains("Remedy") || msg.contains("no remedy"), "{msg}");
}

#[test]
fn a_result_lists_every_term_of_its_minimum() {
    let r = wind_exact(
        dec!(2000),
        ratio(dec!(1800), dec!(2000)),
        Some(dec!(1400)),
        Some(dec!(1600)),
        dec!(600),
        dec!(3000),
    )
    .unwrap();
    let bindings: Vec<_> = r.terms().iter().map(|t| t.binding).collect();
    assert_eq!(bindings, [Binding::CorrectedTheoretical, Binding::Market, Binding::Available]);
    assert_eq!(r.binding(), Binding::Market);
    assert_eq!(r.limit_kw(), dec!(600));
}
