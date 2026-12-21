//! Properties over arbitrary inputs: no input panics, signs and clamps hold, more limit
//! never means more lost energy, splits and caps conserve exactly.

#![allow(clippy::arithmetic_side_effects, reason = "test arithmetic on bounded values")]

use bilarem::overbuild::{self, Part};
use bilarem::settlement::{Dialect, lost_energy_from_csv, rows_from_csv};
use bilarem::split::{self, SplitKey};
use bilarem::wind::{self, Correction};
use bilarem::{Direction, dispatchable, round_kwh, solar};
use proptest::prelude::*;
use rust_decimal::Decimal;

fn kw() -> impl Strategy<Value = Decimal> {
    (0i64..10_000_000, 0u32..4).prop_map(|(m, s)| Decimal::new(m, s))
}

/// Anything, including the extremes of the type.
fn any_dec() -> impl Strategy<Value = Decimal> {
    prop_oneof![
        (any::<i64>(), 0u32..28).prop_map(|(m, s)| Decimal::new(m, s)),
        Just(Decimal::MAX),
        Just(Decimal::MIN),
        Just(Decimal::ZERO),
    ]
}

fn opt(s: impl Strategy<Value = Decimal>) -> impl Strategy<Value = Option<Decimal>> {
    proptest::option::of(s)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn no_input_panics(a in any_dec(), b in any_dec(), c in any_dec(), d in any_dec(), e in opt(any_dec())) {
        let _ = wind::exact(&wind::ExactInputs { theoretical_kw: a, correction: Correction::Ratio { actual_kw: b, theoretical_kw: c }, market_kw: e, available_kw: None, limit_kw: d, rated_kw: a });
        let _ = wind::exact(&wind::ExactInputs { theoretical_kw: a, correction: Correction::Bin { factor: b }, market_kw: None, available_kw: e, limit_kw: d, rated_kw: c });
        let _ = wind::flat_rate(&wind::FlatRateInputs { last_unrestricted_kw: a, installed_kw: b, market_kw: e, available_kw: e, limit_kw: d });
        let _ = solar::exact(&solar::ExactInputs { irradiance_kw_m2: a, reference: solar::Reference { actual_kw: b, irradiance_kw_m2: c }, inverter_kw: d, market_kw: e, available_kw: None, limit_kw: d, rated_kw: a });
        let _ = dispatchable::exact(a, b, Direction::Positive);
        let _ = dispatchable::flat_rate(a, e, b, Direction::Negative);
        let _ = split::pro_rata(a, SplitKey::InstalledCapacity, &[b, c, d]);
        let _ = overbuild::cap(&[Part { lost_kwh: a, installed_kw: b }, Part { lost_kwh: c, installed_kw: d }], b, c);
        let _ = bilarem::balancing::financial_correction(a, b, c);
        // 011-bk8-final-text/SR-004
        let q = "2027-06-01T10:00+02:00".parse().unwrap();
        let _ = bilarem::balancing::reimbursement(q, a, bilarem::balancing::Prices { id_aep_eur_mwh: b, rebap_eur_mwh: c });
        let _ = bilarem::wind::bin::loss_factor(a, b);
        let _ = round_kwh(a);
    }

    #[test]
    fn negative_redispatch_is_never_negative_and_more_limit_never_more(
        theo in kw(), act in kw(), vz in kw(), rated in kw(), lim in kw(), more in kw(), m in opt(kw()), a in opt(kw()),
    ) {
        let run = |l| wind::exact(&wind::ExactInputs { theoretical_kw: theo, correction: Correction::Ratio { actual_kw: act, theoretical_kw: vz }, market_kw: m, available_kw: a, limit_kw: l, rated_kw: rated });
        if let (Ok(lo), Ok(hi)) = (run(lim), run(lim + more)) {
            prop_assert!(lo.kwh() >= Decimal::ZERO);
            prop_assert!(hi.kwh() <= lo.kwh());
            prop_assert!(lo.bound_kw() <= rated.max(Decimal::ZERO) || lo.binding() != bilarem::Binding::CorrectedTheoretical);
            prop_assert_eq!(lo.terms().iter().map(|t| t.kw).min(), Some(lo.bound_kw()));
        }
    }

    #[test]
    fn dispatchable_signs_follow_the_direction(p in kw(), l in kw(), avail in opt(kw())) {
        prop_assert!(dispatchable::exact(p, l, Direction::Negative).unwrap().kwh() >= Decimal::ZERO);
        prop_assert!(dispatchable::exact(p, l, Direction::Positive).unwrap().kwh() <= Decimal::ZERO);
        prop_assert!(dispatchable::flat_rate(p, avail, l, Direction::Negative).unwrap().kwh() >= Decimal::ZERO);
        prop_assert!(dispatchable::flat_rate(p, avail, l, Direction::Positive).unwrap().kwh() <= Decimal::ZERO);
    }

    #[test]
    fn the_split_conserves_exactly(v in kw(), w in proptest::collection::vec(1i64..1_000_000, 1..20)) {
        let weights: Vec<Decimal> = w.into_iter().map(Decimal::from).collect();
        let s = split::pro_rata(v, SplitKey::SiteYield, &weights).unwrap();
        prop_assert_eq!(s.parts.iter().copied().sum::<Decimal>(), v);
        prop_assert!(s.parts.iter().all(|p| *p >= Decimal::ZERO));
    }

    #[test]
    fn the_overbuild_cap_conserves_and_never_raises(
        parts in proptest::collection::vec((kw(), 1i64..100_000), 1..10), conn in kw(), fed in kw(),
    ) {
        let parts: Vec<Part> = parts.into_iter().map(|(l, i)| Part { lost_kwh: l, installed_kw: Decimal::from(i) }).collect();
        let c = overbuild::cap(&parts, conn, fed).unwrap();
        let before: Decimal = parts.iter().map(|p| p.lost_kwh).sum();
        let after: Decimal = c.parts.iter().copied().sum();
        prop_assert_eq!(after, before.min(c.cap_kwh));
        for (p, q) in parts.iter().zip(&c.parts) {
            prop_assert!(*q <= p.lost_kwh);
            prop_assert!(*q >= Decimal::ZERO);
        }
    }

    #[test]
    fn rounding_is_idempotent_and_within_half_a_watt_hour(v in any_dec()) {
        let r = round_kwh(v);
        prop_assert_eq!(round_kwh(r), r);
        if let Some(diff) = v.checked_sub(r) {
            prop_assert!(diff.abs() <= Decimal::new(5, 4));
        }
    }
}

// ---------------------------------------------------------------------------------------
// Measure settlement (002-measure-settlement): settle and compare.

use bilarem::limit::Limit;
use bilarem::settlement::{Plant, Reported, Row};
use bilarem::{Measure, Method, QuarterHour, Restriction, compare, settle};

/// 24 quarter hours from 2026-07-14 08:00 Berlin; the measure is the four from 11:00.
/// Reported long before any measure of these tests.
fn early() -> jiff::Timestamp {
    "2026-07-13T12:00Z".parse().unwrap()
}

fn grid() -> Vec<QuarterHour> {
    let first: QuarterHour = "2026-07-14T08:00+02:00".parse().unwrap();
    std::iter::successors(Some(first), |q| q.next()).take(24).collect()
}

fn the_measure(direction: Direction) -> Measure {
    Measure::new(
        "2026-07-14T11:00+02:00".parse().unwrap(),
        "2026-07-14T12:00+02:00".parse().unwrap(),
        direction,
    )
    .unwrap()
}

prop_compose! {
    fn any_row()(
        at in 0usize..24, actual in opt(any_dec()), fully in any::<bool>(), restricted in any::<bool>(),
        theo in opt(any_dec()), irr in opt(any_dec()), plan in opt(any_dec()), lim in opt(any_dec()),
        market in opt(any_dec()), avail in opt(any_dec()), factor in opt(any_dec()),
        market_at in 0usize..24,
    ) -> Row {
        let at_quarter = |i: usize| grid().into_iter().nth(i).unwrap().start();
        let q = grid().into_iter().nth(at).unwrap();
        Row {
            quarter: q, actual_kw: actual, partly_measured: !fully,
            restriction: restricted.then_some(Restriction::Redispatch),
            theoretical_kw: theo, irradiance_kw_m2: irr, planned_kw: plan,
            limit: lim.map(|kw| Limit::Toleration { actual_kw: kw }),
            market: market.map(|kw| Reported { kw, reported_at: at_quarter(market_at) }),
            available_kw: avail,
            wind_bin_factor: factor,
        }
    }
}

fn any_plant() -> impl Strategy<Value = Plant> {
    (0usize..4, any_dec(), any_dec()).prop_map(|(k, a, b)| match k {
        0 => Plant::wind_onshore(a).with_installed_kw(b),
        1 => Plant::wind_offshore(a),
        2 => Plant::solar(a, b),
        _ => Plant::non_fluctuating(a),
    })
}

fn any_method() -> impl Strategy<Value = Method> {
    prop_oneof![Just(Method::Exact), Just(Method::Simplified), Just(Method::FlatRate), Just(Method::WindBin)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    /// 002-measure-settlement/SR-002 and SC-003: no row set panics; a settlement's total
    /// is the sum of its rounded quarter hours. 004-ramps-and-reports/SR-003 and
    /// 011-bk8-final-text/SR-004: the rows carry random report times.
    #[test]
    fn settle_never_panics_and_totals_the_rounded_values(
        rows in proptest::collection::vec(any_row(), 0..40), plant in any_plant(), method in any_method(),
        positive in any::<bool>(), theirs in proptest::collection::vec((0usize..24, any_dec()), 0..30),
    ) {
        let m = the_measure(if positive { Direction::Positive } else { Direction::Negative });
        if let Ok(s) = settle(&m, &plant, method, &rows) {
            prop_assert_eq!(s.quarters().len(), 4);
            // 011-bk8-final-text/SR-001: only a market adjustment reported at or after the
            // start of its quarter hour is left out.
            for i in s.ignored() {
                prop_assert!(i.value.reported_at >= i.quarter.start());
            }
            prop_assert_eq!(s.total_kwh(), s.quarters().iter().map(|q| q.rounded_kwh()).sum::<Decimal>());
            let theirs: Vec<(QuarterHour, Decimal)> =
                theirs.into_iter().map(|(i, v)| (grid().into_iter().nth(i).unwrap(), v)).collect();
            let _ = compare(&s, &theirs);
            let _ = s.to_string();
            // 005-data-contract SC-002: our CSV reads back as the values we sent.
            for dialect in [Dialect::English, Dialect::German] {
                let back = lost_energy_from_csv(&s.to_csv(dialect)).unwrap();
                prop_assert!(compare(&s, &back).unwrap().agrees());
            }
        }
    }

    /// 005-data-contract/SR-004: the CSV readers never panic, on noise or on a valid
    /// header with arbitrary fields.
    #[test]
    fn csv_readers_never_panic(
        noise in "[a-z_;,.:+0-9 TZ\"\r\n\u{feff}-]{0,300}",
        cells in proptest::collection::vec("[a-z_0-9.,:+ -]{0,24}", 0..60),
    ) {
        let _ = rows_from_csv(&noise);
        let _ = lost_energy_from_csv(&noise);
        let header = "quarter,actual_kw,partly_measured,restriction,theoretical_kw,limit,instructed_kw,market_kw,market_reported_at";
        let body: Vec<String> = cells.chunks(9).map(|c| c.join(",")).collect();
        let text = format!("{header}\n{}", body.join("\n"));
        let _ = rows_from_csv(&text);
        let _ = rows_from_csv(&text.replace(',', ";"));
        let _ = lost_energy_from_csv(&format!("quarter,kwh\n{}", body.join("\n")));
    }

    /// SC-002: wind simplified through settle equals wind::exact with the same window.
    #[test]
    fn settle_equals_the_rule(
        before in proptest::collection::vec(kw(), 4), vz_theo in 1i64..1_000_000,
        inside in proptest::collection::vec((kw(), kw(), opt(kw())), 4), rated in kw(),
    ) {
        let m = the_measure(Direction::Negative);
        let quarters = grid();
        let mut rows: Vec<Row> = quarters.iter().skip(8).zip(&before)
            .map(|(&q, &a)| Row::new(q).actual(a).theoretical(Decimal::from(vz_theo))).collect();
        rows.extend(quarters.iter().skip(12).zip(&inside).map(|(&q, &(theo, lim, market))| {
            let row = Row::new(q).restricted(Restriction::Redispatch).theoretical(theo).limit(Limit::Toleration { actual_kw: lim });
            match market { Some(kw) => row.market(kw, early()), None => row }
        }));
        let candidates: Vec<wind::Candidate> = quarters.iter().skip(8).zip(&before)
            .map(|(&quarter, &actual_kw)| wind::Candidate { quarter, actual_kw, theoretical_kw: Decimal::from(vz_theo), fully_measured: true, restriction: None })
            .collect();
        let window = wind::comparison_window(&candidates, &m, rated);
        let settled = settle(&m, &Plant::wind_onshore(rated), Method::Simplified, &rows);
        match (window, settled) {
            (Ok(w), Ok(s)) => {
                for (q, &(theo, lim, market)) in s.quarters().iter().zip(&inside) {
                    let by_hand = wind::exact(&wind::ExactInputs { theoretical_kw: theo, correction: (&w).into(), market_kw: market, available_kw: None, limit_kw: lim, rated_kw: rated }).unwrap();
                    prop_assert_eq!(&q.result, &by_hand);
                }
            }
            (Err(a), Err(b)) => prop_assert_eq!(a, b),
            (w, s) => prop_assert!(false, "window {:?} but settle {:?}", w, s),
        }
    }

    /// 002-measure-settlement/SR-006 and SC-006: compare flags exactly the perturbed
    /// quarter hours.
    #[test]
    fn compare_flags_exactly_the_perturbed(
        plan in proptest::collection::vec(kw(), 4), lim in kw(),
        deltas in proptest::collection::vec(prop_oneof![Just(0i64), -5_000i64..5_000], 4),
        noise in proptest::collection::vec(-4i64..=4, 4),
    ) {
        let m = the_measure(Direction::Negative);
        let rows: Vec<Row> = m.quarter_hours().zip(&plan)
            .map(|(q, &p)| Row::new(q).planned(p).limit(Limit::ReferenceProfile { instructed_kw: lim })).collect();
        let s = settle(&m, &Plant::non_fluctuating(dec_max()), Method::Exact, &rows).unwrap();
        let theirs: Vec<(QuarterHour, Decimal)> = s.quarters().iter().zip(deltas.iter().zip(&noise))
            .map(|(q, (&d, &n))| (q.quarter, q.result.rounded_kwh() + Decimal::new(d, 3) + Decimal::new(n, 4)))
            .collect();
        let c = compare(&s, &theirs).unwrap();
        let flagged: Vec<QuarterHour> = c.differences.iter().map(|d| d.quarter).collect();
        let perturbed: Vec<QuarterHour> = s.quarters().iter().zip(&deltas).filter(|(_, d)| **d != 0).map(|(q, _)| q.quarter).collect();
        prop_assert_eq!(flagged, perturbed);
        prop_assert_eq!(c.total_difference_kwh, deltas.iter().map(|&d| Decimal::new(d, 3)).sum::<Decimal>());
        prop_assert_eq!(c.agrees(), deltas.iter().all(|&d| d == 0));
    }
}

fn dec_max() -> Decimal {
    Decimal::from(1_000_000_000)
}

/// A non-fluctuating TR settled exactly: `(plan − limit) × ¼ h` per quarter hour.
fn planned_tr(m: &Measure, installed: Decimal, plan: &[Decimal], lim: Decimal) -> bilarem::Settlement {
    let rows: Vec<Row> = m
        .quarter_hours()
        .zip(plan)
        .map(|(q, &p)| Row::new(q).planned(p).limit(Limit::ReferenceProfile { instructed_kw: lim }))
        .collect();
    settle(m, &Plant::non_fluctuating(installed), Method::Exact, &rows).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    /// 003-location-and-clearing/SR-003 and SC-002: every part is `overbuild::cap` on the
    /// exact values; every total is the sum of the rounded parts.
    #[test]
    fn settle_location_cuts_as_overbuild_cap(
        farm in proptest::collection::vec((kw(), proptest::collection::vec(kw(), 4), kw()), 1..7),
        connection in kw(), fed in proptest::collection::vec(kw(), 4),
    ) {
        let m = the_measure(Direction::Negative);
        let trs: Vec<_> = farm.iter().map(|(inst, plan, lim)| planned_tr(&m, *inst, plan, *lim)).collect();
        let fed_in: Vec<(QuarterHour, Decimal)> = m.quarter_hours().zip(fed.iter().copied()).collect();
        let by_hand: Result<Vec<overbuild::Capped>, bilarem::Error> = (0..4)
            .map(|i| {
                let parts: Vec<Part> = trs.iter().map(|s| Part { lost_kwh: s.quarters()[i].result.kwh(), installed_kw: s.plant().installed_kw() }).collect();
                overbuild::cap(&parts, connection, fed[i])
            })
            .collect();
        match (bilarem::settle_location(&trs, connection, &fed_in), by_hand) {
            (Ok(loc), Ok(caps)) => {
                for (i, cap) in caps.iter().enumerate() {
                    let ours: Vec<Decimal> = loc.trs().iter().map(|s| s.quarters()[i].kwh()).collect();
                    prop_assert_eq!(&ours, &cap.parts);
                    prop_assert_eq!(loc.quarters()[i].cap_kwh, cap.cap_kwh);
                    prop_assert_eq!(loc.quarters()[i].cut_kwh, cap.excess_kwh);
                }
                for s in loc.trs() {
                    prop_assert_eq!(s.total_kwh(), s.quarters().iter().map(|q| round_kwh(q.kwh())).sum::<Decimal>());
                    prop_assert!(s.quarters().iter().all(|q| q.cut_kwh >= Decimal::ZERO && q.kwh() >= Decimal::ZERO));
                }
                prop_assert_eq!(loc.total_kwh(), loc.trs().iter().map(|s| s.total_kwh()).sum::<Decimal>());
            }
            (Err(a), Err(b)) => prop_assert_eq!(a, b),
            (a, b) => prop_assert!(false, "settle_location {:?} but by hand {:?}", a.map(|l| l.total_kwh()), b),
        }
    }

    /// 003-location-and-clearing/SR-004: no input to settle_location panics.
    #[test]
    fn settle_location_never_panics(
        farm in proptest::collection::vec((any_dec(), proptest::collection::vec(kw(), 4), kw()), 0..5),
        connection in any_dec(), fed in proptest::collection::vec((0usize..24, any_dec()), 0..8),
    ) {
        let m = the_measure(Direction::Negative);
        let trs: Vec<_> = farm.iter()
            .filter_map(|(inst, plan, lim)| {
                let rows: Vec<Row> = m.quarter_hours().zip(plan).map(|(q, &p)| Row::new(q).planned(p).limit(Limit::ReferenceProfile { instructed_kw: *lim })).collect();
                settle(&m, &Plant::non_fluctuating(*inst), Method::Exact, &rows).ok()
            })
            .collect();
        let fed_in: Vec<(QuarterHour, Decimal)> = fed.into_iter().map(|(i, v)| (grid().into_iter().nth(i).unwrap(), v)).collect();
        if let Ok(loc) = bilarem::settle_location(&trs, connection, &fed_in) {
            let _ = loc.to_string();
            for s in loc.trs() {
                let _ = s.to_string();
                let _ = s.to_csv(bilarem::settlement::Dialect::English);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Keyed inputs (010-unambiguous-inputs): the order of a list never decides.

use bilarem::balancing::BalancingModel;
use bilarem::method::{self, Election, Facts, Metering};
use bilarem::wind::CertifiedCurve;
use bilarem::wind::bin::{Bin, Factors, Sources};
use bilarem::{Error, PlantKind};

/// A list and one of its orderings.
fn two_orders<T: Clone + std::fmt::Debug>(
    item: impl Strategy<Value = T>,
    len: std::ops::Range<usize>,
) -> impl Strategy<Value = (Vec<T>, Vec<T>)> {
    proptest::collection::vec(item, len).prop_flat_map(|v| (Just(v.clone()), Just(v).prop_shuffle()))
}

fn election() -> impl Strategy<Value = Election> {
    (any_method(), any::<bool>(), 2026i16..2029, 1i8..13).prop_map(|(method, annual, y, m)| {
        let day = jiff::civil::date(y, m, 1);
        if annual {
            Election::Annual { method, declared_on: day }
        } else {
            Election::Initial { method, from: day }
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    /// SC-001: every order of a list of factors gives the same set or the same error, and
    /// a set never holds a duplicate or a negative factor.
    #[test]
    fn the_order_of_bin_factors_does_not_matter(
        (a, b) in two_orders((0u32..40, -50i64..1500).prop_map(|(i, f)| (Bin::from_index(i), Decimal::new(f, 3))), 0..8),
        speed in 0i64..300,
    ) {
        let set = Factors::new(a.iter().copied());
        prop_assert_eq!(&set, &Factors::new(b));
        let mut bins: Vec<Bin> = a.iter().map(|(bin, _)| *bin).collect();
        bins.sort_unstable();
        bins.dedup();
        prop_assert_eq!(set.is_ok(), bins.len() == a.len() && a.iter().all(|(_, f)| *f >= Decimal::ZERO));
        if let Ok(month) = set {
            prop_assert_eq!(month.iter().count(), a.len());
            let curve = CertifiedCurve::new(
                &[(Decimal::from(3), Decimal::ZERO), (Decimal::from(12), Decimal::from(3000))],
                Decimal::from(3),
                Decimal::from(25),
            ).unwrap();
            let found = Sources { month, ..Sources::default() }.resolve(Decimal::new(speed, 1), &curve).unwrap();
            prop_assert!(found.factor >= Decimal::ZERO);
        }
    }

    /// SC-001: every order of the elections gives the same method or the same error.
    #[test]
    fn the_order_of_elections_does_not_matter((a, b) in two_orders(election(), 0..6), month in 1i8..13) {
        let facts = Facts {
            kind: PlantKind::WindOffshore,
            model: BalancingModel::Forecast,
            metering: Metering::Since(jiff::civil::date(2020, 1, 1)),
            flat_rate_at_publication: true,
            weather_measured_at_tr: false,
            wind_bin_factors_agreed: true,
            exact_on_request: false,
        };
        let day = jiff::civil::date(2028, month, 15);
        let found = method::applicable(&facts, &a, day);
        prop_assert_eq!(&found, &method::applicable(&facts, &b, day));
        if let Err(Error::ConflictingElections { methods: [x, y], .. }) = found {
            prop_assert!(x != y);
        }
    }

    /// The mean of any twelve sets neither panics nor leaves the range of its factors.
    #[test]
    fn the_twelve_month_mean_stays_in_range(factors in proptest::collection::vec(opt(any_dec()), 12)) {
        let bin = Bin::from_index(10);
        let sets: Vec<Factors> =
            factors.iter().map(|f| Factors::new(f.map(|f| (bin, f.abs()))).unwrap()).collect();
        if let Ok(mean) = Factors::twelve_month_mean(&sets.try_into().unwrap()) {
            let given: Vec<Decimal> = factors.iter().flatten().map(|f| f.abs()).collect();
            prop_assert_eq!(mean.get(bin).is_some(), !given.is_empty());
            if let (Some(m), Some(lo), Some(hi)) = (mean.get(bin), given.iter().min(), given.iter().max()) {
                // The quotient is rounded at the last of 28 digits.
                let ulp = *hi * Decimal::new(1, 24) + Decimal::new(1, 24);
                prop_assert!(*lo - ulp <= m && m - ulp <= *hi);
            }
        }
    }
}
