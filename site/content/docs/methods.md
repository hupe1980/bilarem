+++
title = "Methods"
description = "Which BilAReM method applies to a plant on a day: exact, simplified, flat-rate or Wind-Bin, after elections, metering and the end of flat-rate in 2028."
weight = 13
[extra]
group = "Concepts"
chapters = "3.2.1, 3.2.3.1, 3.3"
+++

BilAReM offers each plant several ways to determine what it would have produced, called
methods (*Abrechnungsvarianten*). Which one applies depends on the plant, its balancing
model, its metering, the operator's election and the date. Getting it wrong makes every
number of a measure wrong, so bilarem decides it in one function and tells you why.

## The methods

| Method | Wind and solar (fluctuating) | Other plants (non-fluctuating) |
|---|---|---|
| `Method::Exact` (*Spitzabrechnung*) | weather measured at the plant | the plant's ex-ante planning data |
| `Method::Simplified` (*vereinfachte Spitzabrechnung*) | weather from a provider or a reference plant; **the default** | not available |
| `Method::FlatRate` (*Pauschal-Abrechnung*) | the last unrestricted quarter hour carried forward (wind), the plant-factor table (solar); closed for new choices, ends 31.12.2028 | forecast model |
| `Method::WindBin` (*Wind-Bin-Verfahren*) | offshore wind only, elected yearly | not available |

## Asking which applies

```rust
use bilarem::{Method, PlantKind, balancing::BalancingModel};
use bilarem::method::{self, Election, Facts, Metering, Reason};
use jiff::civil::date;

fn main() -> Result<(), bilarem::Error> {
    let turbine = Facts {
        kind: PlantKind::WindOnshore,
        model: BalancingModel::Forecast,
        metering: Metering::Since(date(2020, 1, 1)),
        flat_rate_at_publication: true,   // settled flat-rate when BilAReM was published
        weather_measured_at_tr: false,
        wind_bin_factors_agreed: false,
        exact_on_request: false,
    };

    // Grandfathered: flat-rate until the end of 2028 ...
    let a = method::applicable(&turbine, &[], date(2028, 12, 31))?;
    assert_eq!((a.method, a.reason), (Method::FlatRate, Reason::FlatRateGrandfathered));
    // ... then the default.
    assert_eq!(method::applicable(&turbine, &[], date(2029, 1, 1))?.method, Method::Simplified);

    // An election by 30 November takes effect on 1 January.
    let elected = [Election::Annual { method: Method::Exact, declared_on: date(2028, 11, 30) }];
    assert_eq!(method::applicable(&turbine, &elected, date(2029, 1, 1))?.method, Method::Exact);

    // `check` refuses a method that does not apply, with the reason.
    assert!(method::check(&turbine, &[], Method::FlatRate, date(2029, 1, 1)).is_err());
    Ok(())
}
```

## The decision, in order

1. **Before 1 July 2026** the previous rules (BK6-20-059) apply: refused.
2. **Wind and solar without quarter-hour metering** are settled flat-rate in the forecast
   model; in the planned-value model there is no method (refused). Once metering starts,
   flat-rate stays until 31 December after three months have passed
   (`method::flat_rate_switch_end`): metering from 1 October switches on 1 January,
   metering from 2 October a year later.
3. **An election in force** decides, if the text admits the method for this plant. The
   latest election whose effective day has come wins; two that name different methods for
   that day are refused, because the text ranks neither above the other.
4. **No election**: non-fluctuating plants are settled exactly in the planned-value model
   and flat-rate in the forecast model; wind and solar stay flat-rate if grandfathered
   (until 31.12.2028), and otherwise take the simplified method.

## Elections

```rust
use bilarem::Method;
use bilarem::method::Election;
use jiff::civil::date;

fn main() -> Result<(), bilarem::Error> {
    // Yearly, by 30.11. for the next calendar year; later, for the year after.
    let late = Election::Annual { method: Method::Exact, declared_on: date(2028, 12, 1) };
    assert_eq!(late.effective_from()?, date(2030, 1, 1));

    // An initial assignment (new plant, new operator, new balance-responsible party)
    // takes effect at the start of a month.
    let initial = Election::Initial { method: Method::Exact, from: date(2027, 3, 1) };
    assert_eq!(initial.effective_from()?, date(2027, 3, 1));
    assert!(Election::Initial { method: Method::Exact, from: date(2027, 3, 2) }.effective_from().is_err());
    Ok(())
}
```

## What closes a method

- **Simplified** is closed where suitable weather data are measured at the plant: then
  only exact applies (3.2.1). Without an election such a plant has no method, and
  `applicable` says so.
- **Flat-rate** for wind and solar is open only to plants settled flat-rate when the
  decision was published, in the forecast model, and only until 31.12.2028.
- **Wind-Bin** is for offshore wind, elected by 30 November for the whole next calendar
  year, and only once the bin factors are determined and agreed with the grid operator
  (3.2.3.1). An initial assignment cannot choose it.
- **Exact for non-fluctuating plants in the forecast model** needs correct ex-ante data
  and the grid operator's agreement (`exact_on_request`).
