"""The Python package against the example files, the documentation and the crate."""

from __future__ import annotations

import json
import math
import re
import sys
import sysconfig
import tomllib
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime
from decimal import Decimal
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo

import pandas as pd
import pytest
from hypothesis import given, settings
from hypothesis import strategies as st

import bilarem

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "examples" / "data"
CASE: dict[str, Any] = json.loads((DATA / "case.json").read_text())
ROWS = (DATA / "rows.csv").read_text()
THEIRS = (DATA / "theirs.csv").read_text()
BERLIN = ZoneInfo("Europe/Berlin")


@pytest.fixture(scope="module")
def ours() -> bilarem.Settlement:
    return bilarem.settle(CASE, ROWS)


def python_blocks(path: Path) -> list[str]:
    return re.findall(r"```python\n(.*?)```", path.read_text(), re.S)


DOCS = [ROOT / "python" / "README.md", ROOT / "site" / "content" / "docs" / "python.md"]


@pytest.mark.parametrize("doc", DOCS, ids=lambda p: p.name)
def test_every_python_example_in_the_docs_runs(doc: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.chdir(DATA)
    blocks = python_blocks(doc)
    assert blocks
    scope: dict[str, Any] = {}
    for block in blocks:
        exec(compile(block, str(doc), "exec"), scope)


def test_the_example_files_settle_and_compare_as_the_command_does(ours: bilarem.Settlement) -> None:
    assert ours.total_kwh == Decimal("1297.50")
    assert (ours.method, ours.chapter, ours.direction) == ("simplified", "3.2.2.2", "negative")
    assert (ours.start, ours.end) == (
        datetime(2026, 7, 14, 8, tzinfo=UTC),
        datetime(2026, 7, 14, 9, tzinfo=UTC),
    )
    assert [q.rounded_kwh for q in ours.quarters] == [
        Decimal(x) for x in ("300", "322.5", "600", "75")
    ]
    assert [q.terms[0] for q in ours.quarters][2] == ("rated_cap", Decimal("3000"))
    assert "rated_cap;3000;600;0,000;600,000" in ours.to_csv(german=True)
    assert str(ours).startswith("Lost energy of one onshore wind TR, simplified method")
    c = bilarem.compare(ours, THEIRS)
    assert (c.agrees, c.total_difference_kwh, c.ours_total_kwh) == (
        False,
        Decimal("37.500"),
        Decimal("1297.50"),
    )
    assert [(d.quarter.astimezone(BERLIN).hour, d.binding) for d in c.differences] == [
        (10, "rated_cap")
    ]
    assert c.missing_theirs == [] and c.missing_ours == []
    assert "Differ by +37.500 kWh" in str(c)


def test_our_csv_reads_back_and_agrees(ours: bilarem.Settlement) -> None:
    for german in (False, True):
        assert bilarem.compare(ours, ours.to_csv(german=german)).agrees


def json_rows() -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for line in ROWS.splitlines()[1:]:
        quarter, actual, restriction, theoretical, limit, instructed = line.split(",")
        row: dict[str, Any] = {
            "quarter": datetime.fromisoformat(quarter).replace(tzinfo=BERLIN),
            "actual_kw": int(actual),
            "theoretical_kw": Decimal(theoretical),
        }
        if restriction:
            row["restriction"] = restriction
            row["limit"] = {"case": limit, "actual_kw": float(actual), "instructed_kw": instructed}
        rows.append(row)
    return rows


def test_rows_read_alike_from_csv_frames_and_mappings(ours: bilarem.Settlement) -> None:
    frame = pd.read_csv(DATA / "rows.csv")
    aware = frame.assign(quarter=pd.to_datetime(frame["quarter"]).dt.tz_localize("Europe/Berlin"))
    for rows in (frame, aware, json_rows(), ROWS.replace(",", ";")):
        assert bilarem.settle(CASE, rows) == ours
    assert bilarem.settle({**CASE, "rows": json_rows()}) == ours


def test_their_values_read_from_csv_frames_series_and_mappings(ours: bilarem.Settlement) -> None:
    frame = pd.read_csv(DATA / "theirs.csv", sep=";", decimal=",")
    series = pd.Series(
        frame["Ausfallarbeit kWh"].to_numpy(),
        index=pd.to_datetime(frame["Viertelstunde"], format="%d.%m.%Y %H:%M").dt.tz_localize(
            "Europe/Berlin"
        ),
    )
    mapping = {q.quarter: q.kwh for q in ours.quarters}
    pairs = [(q.quarter.isoformat(), str(q.kwh)) for q in ours.quarters]
    for theirs in (frame, series):
        assert bilarem.compare(ours, theirs).total_difference_kwh == Decimal("37.500")
    assert bilarem.compare(ours, mapping).agrees
    assert bilarem.compare(ours, pairs).agrees


def test_polars_frames_read_like_pandas(ours: bilarem.Settlement) -> None:
    # polars has no free-threaded wheel: skipped there.
    pl = pytest.importorskip("polars")
    assert bilarem.settle(CASE, pl.read_csv(DATA / "rows.csv")) == ours
    theirs = pl.read_csv(DATA / "theirs.csv", separator=";", decimal_comma=True)
    assert bilarem.compare(ours, theirs).total_difference_kwh == Decimal("37.500")


def test_records_make_a_data_frame(ours: bilarem.Settlement) -> None:
    frame = pd.DataFrame(ours.records())
    assert list(frame.columns) == [
        "quarter_hour",
        "binding",
        "bound_kw",
        "limit_kw",
        "cut_kwh",
        "lost_energy_kwh",
    ]
    assert frame["lost_energy_kwh"].sum() == Decimal("1297.50")
    assert str(frame["quarter_hour"].dt.tz) == "UTC"
    differences = pd.DataFrame(bilarem.compare(ours, THEIRS).records())
    assert list(differences.columns) == [
        "quarter_hour",
        "ours_kwh",
        "theirs_kwh",
        "difference_kwh",
        "binding",
    ]
    assert list(differences["difference_kwh"]) == [Decimal("37.500")]
    assert bilarem.compare(ours, ours.to_csv()).records() == []


def test_notebooks_show_the_trace(ours: bilarem.Settlement) -> None:
    # 008-free-threaded-python/SR-003: escaped.
    comparison = bilarem.compare(ours, THEIRS)
    for result in (ours, comparison):
        html = result._repr_html_()
        assert html.startswith("<pre>") and html.endswith("</pre>")
        assert html.removeprefix("<pre>").removesuffix("</pre>") == str(result).replace(
            "&", "&amp;"
        ).replace("<", "&lt;").replace(">", "&gt;")


def leaves(value: Any, key: str = "") -> Iterator[tuple[str, Any]]:
    if isinstance(value, dict):
        for k, v in value.items():
            yield from leaves(v, k)
    elif isinstance(value, list):
        for v in value:
            yield from leaves(v, key)
    else:
        yield key, value


def test_to_dict_has_no_number_or_instant_left_as_text(ours: bilarem.Settlement) -> None:
    comparison = bilarem.compare(ours, THEIRS)
    solar = bilarem.settle(
        {
            **CASE,
            "plant": {"kind": "solar", "rated_kw": "1000", "inverter_kw": "800"},
            "method": "flat_rate",
        },
        "quarter,actual_kw,limit,instructed_kw\n2026-07-14 09:45,500,,\n"
        "2026-07-14 10:00,,reference_profile,300\n2026-07-14 10:15,,reference_profile,300\n"
        "2026-07-14 10:30,,reference_profile,300\n2026-07-14 10:45,,reference_profile,300\n",
    )
    for d in (ours.to_dict(), comparison.to_dict(), solar.to_dict()):
        assert list(d)[:2] in (["plant", "method"], ["differences", "missing_theirs"])
        for key, leaf in leaves(d):
            if isinstance(leaf, str) and key != "chapter":
                assert not re.fullmatch(r"-?\d+(\.\d+)?|\d{4}-\d\d-\d\dT.*", leaf), (key, leaf)
    assert ours.to_dict()["total_kwh"] == Decimal("1297.50")
    assert ours.to_dict()["chapter"] == "3.2.2.2"


def test_numbers_are_exact_whatever_their_type() -> None:
    # 007-python-package/SR-002: one door for numbers.
    def total(rated: Any) -> Decimal:
        return bilarem.settle(
            {**CASE, "plant": {"kind": "wind_onshore", "rated_kw": rated}}, ROWS
        ).total_kwh

    assert (
        total(3000)
        == total("3000")
        == total(Decimal("3000"))
        == total(3000.0)
        == Decimal("1297.50")
    )
    assert total(Decimal("3E+3")) == Decimal("1297.50")
    capped = bilarem.settle(
        {**CASE, "plant": {"kind": "wind_onshore", "rated_kw": 0.1 + 0.2}}, ROWS
    )
    assert capped.quarters[0].bound_kw == Decimal("0.30000000000000004")


def test_nan_is_an_empty_field_and_infinity_an_error() -> None:
    rows = json_rows()
    rows[0]["wind_bin_factor"] = math.nan
    rows[0]["restriction"] = None
    assert bilarem.settle(CASE, rows).total_kwh == Decimal("1297.50")
    for bad in (math.inf, Decimal("NaN")):
        with pytest.raises(bilarem.Error, match="finite"):
            bilarem.settle({**CASE, "plant": {"kind": "wind_onshore", "rated_kw": bad}}, ROWS)


def test_values_of_no_known_kind_are_type_errors() -> None:
    # 007-python-package/SR-002: a datetime without a zone is refused, not guessed.
    with pytest.raises(TypeError, match="naive datetime"):
        bilarem.compare(bilarem.settle(CASE, ROWS), {datetime(2026, 7, 14, 10): 1})
    with pytest.raises(TypeError, match="cannot read a object"):
        bilarem.settle({**CASE, "method": object()}, ROWS)
    with pytest.raises(TypeError, match="keys must be str"):
        bilarem.settle({**CASE, 1: "x"}, ROWS)  # type: ignore[dict-item]


def test_csv_errors_list_every_problem_by_place() -> None:
    # 007-python-package/SR-003: places, never the file's text.
    with pytest.raises(bilarem.CsvError) as caught:
        bilarem.settle(CASE, "quarter,actual_kw\nsoon,9OO\n")
    e = caught.value
    assert isinstance(e, bilarem.Error) and isinstance(e, ValueError)
    assert [(p.line, p.field, p.column) for p in e.problems] == [
        (2, 1, "quarter"),
        (2, 2, "actual_kw"),
    ]
    assert "soon" not in str(e) and "9OO" not in str(e)
    assert e.remedy is not None and e.chapter is None
    assert (
        repr(e.problems[1])
        == "CsvProblem(line=2, field=2, column='actual_kw', problem='not a number')"
    )
    assert len(set(e.problems)) == 2


def test_errors_name_the_chapter_and_the_remedy() -> None:
    with pytest.raises(bilarem.Error) as caught:
        bilarem.settle({**CASE, "method": "wind_bin"}, ROWS)
    assert caught.value.chapter is not None and caught.value.remedy
    with pytest.raises(bilarem.Error, match=r"unknown field `foo`.*docs/data"):
        bilarem.settle({**CASE, "foo": 1}, ROWS)
    # 009-strict-json/SR-001: a field of another variant is refused, not dropped.
    toleration = {"case": "toleration", "actual_kw": "300", "instructed_kw": "500"}
    with pytest.raises(bilarem.Error, match=r"rows\[0\]: unknown field `instructed_kw`"):
        bilarem.settle(CASE, [{"quarter": "2026-07-14T10:00+02:00", "limit": toleration}])
    with pytest.raises(bilarem.Error, match=r"rows\[1\]"):
        bilarem.settle(CASE, [{"quarter": "2026-07-14T09:00+02:00"}, {"quarter": "soon"}])
    assert (bilarem.Error.chapter, bilarem.Error.remedy, bilarem.CsvError.problems) == (
        None,
        None,
        (),
    )


def test_the_reimbursement_is_exact_signed_and_dated() -> None:
    """011-bk8-final-text/SR-003: BK8-26-001-A 2, from 01.01.2027 to 31.12.2031."""
    berlin = ZoneInfo("Europe/Berlin")
    q = datetime(2027, 3, 1, 10, tzinfo=berlin)
    assert bilarem.reimbursement(q, Decimal(1000), id_aep=80, rebap=120) == Decimal("92.35")
    assert bilarem.reimbursement(q, 1000, id_aep=-200, rebap=-100) == Decimal("-171.15")
    with pytest.raises(bilarem.Error) as late:
        bilarem.reimbursement(
            datetime(2026, 12, 31, 23, 45, tzinfo=berlin), 1000, id_aep=80, rebap=120
        )
    assert late.value.chapter == "BK8-26-001-A 2"
    assert "Mitteilung Nr. 12" in str(late.value.remedy)
    with pytest.raises(TypeError):
        bilarem.reimbursement(q, 1000, 80, 120)  # type: ignore[call-arg]


def test_settlements_run_in_parallel_threads(ours: bilarem.Settlement) -> None:
    # 008-free-threaded-python/SR-001: on 3.14t and 3.15t these threads run at once.
    with ThreadPoolExecutor(8) as pool:
        assert all(s == ours for s in pool.map(lambda _: bilarem.settle(CASE, ROWS), range(64)))
        # One settlement shared by every thread.
        comparisons = pool.map(lambda _: bilarem.compare(ours, THEIRS).to_dict(), range(64))
        assert len({json.dumps(c, default=str) for c in comparisons}) == 1


def test_free_threaded_python_keeps_the_gil_off() -> None:
    if sys.version_info < (3, 14) or not sysconfig.get_config_var("Py_GIL_DISABLED"):
        pytest.skip("not a free-threaded build")
    else:
        # 008-free-threaded-python/SR-002: importing a module that needs the GIL would
        # have turned it back on.
        assert not sys._is_gil_enabled()


def test_reprs(ours: bilarem.Settlement) -> None:
    assert repr(ours) == "<Settlement simplified, 1297.50 kWh>"
    assert repr(ours.quarters[2]) == "<Quarter 2026-07-14T08:30:00Z, rated_cap, 600.00 kWh>"
    assert repr(bilarem.compare(ours, THEIRS)) == "<Comparison differs, 37.500 kWh apart>"


def test_the_package_is_the_crate() -> None:
    for manifest in (ROOT / "Cargo.toml", ROOT / "python" / "Cargo.toml"):
        assert bilarem.__version__ == tomllib.loads(manifest.read_text())["package"]["version"]
    for name in ("LICENSE-MIT", "LICENSE-APACHE"):
        assert (ROOT / "python" / name).read_bytes() == (ROOT / name).read_bytes()
    assert bilarem.CLEARING_THRESHOLD_KWH == Decimal(100)


def test_a_berlin_time_in_the_repeated_hour_is_refused() -> None:
    # 007-python-package/SR-002: 02:15 on 25 October 2026 happens twice.
    with pytest.raises(bilarem.CsvError) as caught:
        bilarem.settle(CASE, "quarter,actual_kw\n2026-10-25 02:15,5\n")
    assert [p.column for p in caught.value.problems] == ["quarter"]


def test_caller_text_in_errors_has_no_control_characters() -> None:
    # 007-python-package/SR-003, 009-strict-json/SR-003: an unknown field name that would
    # clear a terminal.
    with pytest.raises(bilarem.Error) as caught:
        bilarem.settle({**CASE, "foo\x1b[2J\n": 1}, ROWS)
    message = str(caught.value)
    assert "\x1b" not in message and "\n" not in message
    assert "foo\\u{1b}[2J\\u{a}" in message


def nested(depth: int) -> list[Any]:
    value: list[Any] = []
    for _ in range(depth):
        value = [value]
    return value


def test_deep_nesting_is_refused_not_a_crash() -> None:
    # 007-python-package/SR-001: deeper than any case, far deeper than the native stack.
    rows = json_rows()
    rows[0]["actual_kw"] = nested(100_000)
    with pytest.raises(bilarem.Error, match="nested deeper than 16"):
        bilarem.settle(CASE, rows)
    with pytest.raises(bilarem.Error, match="nested deeper"):
        bilarem.compare(bilarem.settle(CASE, ROWS), [(nested(100_000), 1)])


VALUES = st.recursive(
    st.none()
    | st.booleans()
    | st.integers()
    | st.floats()
    | st.decimals()
    | st.text(max_size=20)
    | st.datetimes(timezones=st.just(UTC))
    | st.builds(object),
    lambda inner: (
        st.lists(inner, max_size=4) | st.dictionaries(st.text(max_size=8), inner, max_size=4)
    ),
    max_leaves=30,
)


@settings(max_examples=300, deadline=None)
@given(case=VALUES, rows=VALUES | st.text(max_size=200), theirs=VALUES | st.text(max_size=200))
def test_any_value_gives_a_result_or_an_error(case: Any, rows: Any, theirs: Any) -> None:
    # 007-python-package/SR-001: whatever is passed, the interpreter keeps running.
    for call in (
        lambda: bilarem.settle(case, rows),
        lambda: bilarem.settle({**CASE, "rows": case}, rows),
        lambda: bilarem.compare(bilarem.settle(CASE, ROWS), theirs),
    ):
        try:
            call()
        except (bilarem.Error, TypeError):
            pass
