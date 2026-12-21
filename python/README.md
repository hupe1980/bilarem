# bilarem

> **Experimental.** Pre-1.0: the API can change. Test with your counterparties before
> production use.

**Redispatch 2.0 settlement for Python**: the lost energy (*Ausfallarbeit*) of every
curtailed quarter hour, computed exactly as the Bundesnetzagentur's BilAReM
(BK6-23-241) says, with the reason attached. The rules run in Rust, the
[`bilarem`](https://crates.io/crates/bilarem) crate: exact decimals, no floats, no
dependencies.

```sh
pip install bilarem
```

```python
from decimal import Decimal

import bilarem

# A 3 MW wind turbine held at 600 kW for one hour.
case = {
    "measure": {
        "start": "2026-07-14T10:00+02:00",
        "end": "2026-07-14T11:00+02:00",
        "direction": "negative",
    },
    "plant": {"kind": "wind_onshore", "rated_kw": 3000},
    "method": "simplified",
}
# The hour before, and the measure: as Excel saves it, a data frame, or mappings.
rows = """\
quarter,actual_kw,restriction,theoretical_kw,limit,instructed_kw
2026-07-14 09:00,900,,1000,,
2026-07-14 09:15,900,,1000,,
2026-07-14 09:30,900,,1000,,
2026-07-14 09:45,900,,1000,,
2026-07-14 10:00,600,redispatch,2000,request,600
2026-07-14 10:15,600,redispatch,2100,request,600
2026-07-14 10:30,600,redispatch,3500,request,600
2026-07-14 10:45,600,redispatch,1000,request,600
"""
settlement = bilarem.settle(case, rows)
assert settlement.total_kwh == Decimal("1297.50")
print(settlement)  # the trace the other party can check
csv = settlement.to_csv(german=True)  # opens in German Excel

# Their values, per quarter hour: where do we differ, and why?
theirs = {q.quarter: q.rounded_kwh for q in settlement.quarters}
theirs[settlement.quarters[2].quarter] = Decimal("637.5")
comparison = bilarem.compare(settlement, theirs)
assert comparison.differences[0].binding == "rated_cap"
assert not comparison.clearing_threshold_reached  # 37.5 kWh: below 100 kWh
```

- **Exact.** Numbers go in as `Decimal`, `int`, `str` or `float` (read as Python prints
  it) and come out as `Decimal`; instants come out as `datetime` in UTC.
- **pandas and polars** without a dependency: pass a data frame as rows or as their
  values, and `pandas.DataFrame(settlement.records())` gives one row per quarter hour.
- **Reimbursement** in the forecast model (BK8-26-001-A):
  `bilarem.reimbursement(quarter, kwh, id_aep=…, rebap=…)`, exact and signed.
- **Errors explain.** `bilarem.Error` names the chapter and the remedy;
  `bilarem.CsvError` lists every problem of a file by line and column.
- **Typed and free-threaded.** Stubs for mypy and pyright; wheels for CPython 3.11 and
  up, free-threaded 3.14t and later included. In a notebook, a settlement shows its
  trace.

The case format, the CSV columns and the rules:
[hupe1980.github.io/bilarem](https://hupe1980.github.io/bilarem/docs/python/).

Licensed under either of Apache-2.0 or MIT, at your option.
