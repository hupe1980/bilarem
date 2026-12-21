//! Every row of the independent Python recomputation (`tests/oracle/oracle.py`) agrees
//! with bilarem: the same binding term and the same kWh after the one rounding.

use bilarem::wind::CertifiedCurve;
use bilarem::wind::bin::{self, Bin, Factors, Sources};
use bilarem::{Binding, Direction, QuarterHour, dispatchable, round_kwh, solar, wind};
use rust_decimal::Decimal;

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn o(s: &str) -> Option<Decimal> {
    (!s.is_empty()).then(|| d(s))
}

/// `bin:factor|bin:factor`.
fn factors(s: &str) -> Factors {
    let pairs = s.split('|').filter(|p| !p.is_empty()).map(|p| p.split_once(':').unwrap());
    Factors::new(pairs.map(|(b, f)| (Bin::from_index(b.parse().unwrap()), d(f)))).unwrap()
}

fn dir(s: &str) -> Direction {
    if s == "positive" { Direction::Positive } else { Direction::Negative }
}

fn binding(s: &str) -> Binding {
    match s {
        "CorrectedTheoretical" => Binding::CorrectedTheoretical,
        "RatedCap" => Binding::RatedCap,
        "LastUnrestricted" => Binding::LastUnrestricted,
        "Installed" => Binding::Installed,
        "PlantFactor" => Binding::PlantFactor,
        "Inverter" => Binding::Inverter,
        "Market" => Binding::Market,
        "Available" => Binding::Available,
        "Planned" => Binding::Planned,
        other => panic!("unknown binding {other}"),
    }
}

#[test]
fn bilarem_agrees_with_the_oracle_on_every_case() {
    let mut n = 0;
    for line in include_str!("oracle/cases.csv").lines() {
        let f: Vec<&str> = line.split(',').collect();
        let (rule, args) = (f[0], &f[1..f.len() - 2]);
        let expected = o(f[f.len() - 1]).unwrap_or_default(); // empty: an underfilled bin
        let expected_binding = f[f.len() - 2];
        let r = match rule {
            "wind_exact" => wind::exact(&wind::ExactInputs {
                theoretical_kw: d(args[0]),
                correction: wind::Correction::Ratio { actual_kw: d(args[1]), theoretical_kw: d(args[2]) },
                market_kw: o(args[3]),
                available_kw: o(args[4]),
                limit_kw: d(args[5]),
                rated_kw: d(args[6]),
            }),
            "wind_flat" => wind::flat_rate(&wind::FlatRateInputs {
                last_unrestricted_kw: d(args[0]),
                installed_kw: d(args[1]),
                market_kw: o(args[2]),
                available_kw: o(args[3]),
                limit_kw: d(args[4]),
            }),
            "solar_exact" => solar::exact(&solar::ExactInputs {
                irradiance_kw_m2: d(args[0]),
                reference: solar::Reference { actual_kw: d(args[1]), irradiance_kw_m2: d(args[2]) },
                inverter_kw: d(args[3]),
                market_kw: o(args[4]),
                available_kw: o(args[5]),
                limit_kw: d(args[6]),
                rated_kw: d(args[7]),
            }),
            "solar_flat" => solar::flat_rate(&solar::FlatRateInputs {
                quarter: QuarterHour::new(jiff::Timestamp::from_second(args[0].parse().unwrap()).unwrap())
                    .unwrap(),
                installed_kw: d(args[1]),
                inverter_kw: d(args[2]),
                market_kw: o(args[3]),
                available_kw: o(args[4]),
                limit_kw: d(args[5]),
            }),
            "dispatch_exact" => dispatchable::exact(d(args[0]), d(args[1]), dir(args[2])),
            "dispatch_flat" => dispatchable::flat_rate(d(args[0]), o(args[1]), d(args[2]), dir(args[3])),
            "financial_correction" => {
                let v = bilarem::balancing::financial_correction(d(args[0]), d(args[1]), d(args[2])).unwrap();
                assert_eq!(round_kwh(v), expected, "{line}");
                n += 1;
                continue;
            }
            "reimbursement" => {
                let prices =
                    bilarem::balancing::Prices { id_aep_eur_mwh: d(args[1]), rebap_eur_mwh: d(args[2]) };
                let q = "2027-06-01T10:00+02:00".parse().unwrap();
                let v = bilarem::balancing::reimbursement(q, d(args[0]), prices).unwrap();
                assert_eq!(round_kwh(v), expected, "{line}");
                n += 1;
                continue;
            }
            "bin_factor" => {
                let powers: Vec<Decimal> = args[0].split('|').map(d).collect();
                let factor = bin::power_factor(&powers, args[1].parse().unwrap(), d(args[2]));
                match expected_binding {
                    "underfilled" => {
                        assert!(matches!(factor, Err(bilarem::Error::BinUnderfilled { .. })), "{line}");
                    }
                    _ => assert_eq!(factor.unwrap().round_dp(12), d(f[f.len() - 1]), "{line}"),
                }
                n += 1;
                continue;
            }
            "bin_chain" => {
                let curve = CertifiedCurve::new(&[(d("3"), d("0")), (d("12"), d("3000"))], d("3"), d("25"));
                let found = Sources {
                    month: factors(args[1]),
                    previous_month: factors(args[2]),
                    following_month: factors(args[3]),
                    twelve_month_mean: factors(args[4]),
                }
                .resolve(d(args[0]), &curve.unwrap())
                .unwrap();
                assert_eq!(found.factor, d(f[f.len() - 1]), "{line}");
                assert_eq!(format!("{:?}", found.source), expected_binding, "{line}");
                n += 1;
                continue;
            }
            other => panic!("unknown rule {other}"),
        }
        .unwrap_or_else(|e| panic!("{line}: {e}"));
        assert_eq!(r.rounded_kwh(), expected, "{line}: {r}");
        if !r.clamped() {
            assert_eq!(r.binding(), binding(expected_binding), "{line}: {r}");
        }
        n += 1;
    }
    assert_eq!(n, 4000);
}
