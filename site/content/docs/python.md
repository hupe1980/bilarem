+++
title = "Python"
description = "Redispatch 2.0 lost energy in Python: settle, compare and reimburse with Decimal and datetime, from CSV, pandas or polars; typed, free-threaded, no dependencies."
weight = 4
[extra]
group = "Start"
+++

```sh
pip install bilarem
```

The Python package is the crate behind a typed module: the same rules, the same exact
decimals, wheels for CPython 3.11 and up on Linux, macOS and Windows, free-threaded
3.14t and later included, and no dependencies. It takes
the [case](@/docs/data.md#the-case) as a mapping and the [rows](@/docs/data.md#the-rows) as
CSV text, a data frame or mappings.

## Settle

```python
from decimal import Decimal

import pandas as pd

import bilarem

case = {
    "measure": {"start": "2026-07-14T10:00+02:00", "end": "2026-07-14T11:00+02:00",
                "direction": "negative"},
    "plant": {"kind": "wind_onshore", "rated_kw": 3000},
    "method": "simplified",
}
rows = pd.read_csv("rows.csv")              # or the CSV text, or polars
settlement = bilarem.settle(case, rows)

assert settlement.total_kwh == Decimal("1297.50")
assert settlement.chapter == "3.2.2.2"
print(settlement)                           # the trace table
quarters = pd.DataFrame(settlement.records())
assert list(quarters["binding"]) == ["corrected_theoretical"] * 2 + ["rated_cap", "corrected_theoretical"]
settlement.to_csv(german=True)              # for German Excel
```

| | |
|---|---|
| `total_kwh` | Σ of the rounded quarter hours, as exchanged |
| `quarters` | each quarter hour: `kwh` exact, `rounded_kwh`, `binding`, `bound_kw`, `limit_kw`, `terms`, `chapter` |
| `records()` | one mapping per quarter hour, the columns of `to_csv()` |
| `to_dict()` | everything, as `bilarem settle --json` writes it |
| `str()` | the trace the other party can check; a notebook shows it too |

Numbers go in as `Decimal`, `int`, `str` or `float`; a float is read as Python prints it
(`0.1 + 0.2` is `0.30000000000000004`), so pass `Decimal` or `str` where that matters. NaN
and `None` are an empty field. Numbers come out as `Decimal`, instants as `datetime` in
UTC. A `datetime` without a zone is refused: localize it, for example with
`.dt.tz_localize("Europe/Berlin")`. Times written as text follow the
[rows](@/docs/data.md#the-rows), Berlin local time included.

## Compare

```python
theirs = pd.read_csv("theirs.csv", sep=";", decimal=",")   # their CSV export
comparison = bilarem.compare(settlement, theirs)

assert not comparison.agrees
[difference] = comparison.differences
assert difference.difference_kwh == Decimal("37.500")
assert difference.binding == "rated_cap"                  # where to look first
assert not comparison.clearing_threshold_reached          # below 100 kWh
print(comparison)
```

Their values can also be CSV text, a pandas series indexed by quarter hour, or a mapping
from quarter hour to kWh. `pd.DataFrame(comparison.records())` gives one row per
differing quarter hour.

## Reimbursement

In the forecast model the grid operator reimburses the balancing it did not do
(BK8-26-001-A): per quarter hour, the lost energy in MWh times 72.5 % ID-AEP, 27.5 % reBAP
and 1.35 €/MWh. The prices are keywords, so they cannot be swapped.

```python
from datetime import datetime
from zoneinfo import ZoneInfo

q = datetime(2027, 3, 1, 10, tzinfo=ZoneInfo("Europe/Berlin"))
eur = bilarem.reimbursement(q, Decimal("1000"), id_aep=80, rebap=120)
assert eur == Decimal("92.35")                            # signed, unrounded
```

## Threads

Settling and comparing release the GIL, and every result is immutable: share them
between threads freely. On free-threaded Python (3.14t and later) the package keeps the
GIL off, so threads settle in parallel.

## Errors

```python
try:
    bilarem.settle(case, "quarter,actual_kw\n2026-07-14 09:00,9OO\n")
except bilarem.CsvError as e:
    [problem] = e.problems
    assert (problem.line, problem.column) == (2, "actual_kw")
```

`bilarem.Error` is a `ValueError`; its message names the rule and the remedy, and
`chapter` and `remedy` give both as data. `bilarem.CsvError` carries every problem of a
file. A value of no known kind is a `TypeError`; one nested deeper than a case can be is a
`bilarem.Error`. No input stops the interpreter.
