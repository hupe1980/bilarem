"""Lost energy (Ausfallarbeit) of Redispatch 2.0 after BilAReM (BNetzA BK6-23-241).

``settle`` takes the case format of the ``bilarem`` command
(https://hupe1980.github.io/bilarem/docs/data/) as a mapping. Numbers go in as ``Decimal``,
``int``, ``str`` or ``float`` (read as Python prints it), and come out as ``Decimal``.
Instants come out as ``datetime`` in UTC.
"""

from collections.abc import Iterable, Mapping
from datetime import datetime
from decimal import Decimal
from typing import Any, Protocol, final

__all__ = [
    "CLEARING_THRESHOLD_KWH",
    "Comparison",
    "CsvError",
    "CsvProblem",
    "Difference",
    "Error",
    "Quarter",
    "Settlement",
    "__version__",
    "compare",
    "reimbursement",
    "settle",
]

__version__: str

CLEARING_THRESHOLD_KWH: Decimal
"""100 kWh: below it, the process documents advise accepting the values (a draft)."""

class _PandasFrame(Protocol):
    @property
    def columns(self) -> Any: ...
    def to_csv(self, *, index: bool) -> str: ...

class _PolarsFrame(Protocol):
    def write_csv(self) -> str: ...

class _Items(Protocol):
    def items(self) -> Iterable[tuple[Any, Any]]: ...

_Rows = str | _PandasFrame | _PolarsFrame | Iterable[Mapping[str, Any]]
"""CSV text, a pandas or polars data frame, or row mappings in the JSON format."""

_Theirs = str | _PandasFrame | _PolarsFrame | _Items | Iterable[tuple[Any, Any]]
"""CSV text, a data frame, or pairs of quarter hour and kWh (a mapping or a pandas series)."""

def settle(case: Mapping[str, Any], rows: _Rows | None = None) -> Settlement:
    """Settle one measure.

    ``case`` holds ``measure``, ``plant``, ``method`` and optionally ``rows``; ``rows`` adds
    to them. Raises ``Error`` (``CsvError`` for CSV) and ``TypeError`` for a value of no
    known kind, such as a naive ``datetime``.
    """

def compare(settlement: Settlement, theirs: _Theirs) -> Comparison:
    """Compare with the other party's lost energy per quarter hour (BilAReM 6.4.3)."""

def reimbursement(
    quarter: datetime | str,
    lost_kwh: Decimal | int | float | str,
    *,
    id_aep: Decimal | int | float | str,
    rebap: Decimal | int | float | str,
) -> Decimal:
    """The reimbursement of one quarter hour in the forecast model (BK8-26-001-A 2), €.

    ``lost_kwh`` / 1000 * (72.5 % ``id_aep`` + 27.5 % ``rebap`` + 1.35 €/MWh), signed and
    unrounded; ``id_aep`` is the ID1 index where no ID-AEP was determined. Raises ``Error``
    for a quarter hour before 01.01.2027 or after 31.12.2031.
    """

@final
class Settlement:
    """The lost energy of one TR for one measure; ``str()`` is the trace table."""

    @property
    def total_kwh(self) -> Decimal:
        """Σ of the rounded quarter hours, kWh."""
    @property
    def method(self) -> str:
        """The method, e.g. ``simplified``."""
    @property
    def chapter(self) -> str:
        """The method's chapter of BilAReM, e.g. ``3.2.2.2``."""
    @property
    def direction(self) -> str:
        """``negative`` or ``positive``."""
    @property
    def start(self) -> datetime:
        """The first quarter hour's start, UTC."""
    @property
    def end(self) -> datetime:
        """The last quarter hour's end, UTC."""
    @property
    def quarters(self) -> list[Quarter]:
        """Every quarter hour of the measure, in order."""
    def records(self) -> list[dict[str, Any]]:
        """One mapping per quarter hour, the columns of ``to_csv``."""
    def to_dict(self) -> dict[str, Any]:
        """Everything, as the command's ``--json`` writes it."""
    def to_csv(self, *, german: bool = False) -> str:
        """The CSV the other party gets: English, or German Excel."""
    def _repr_html_(self) -> str:
        """The trace, in a notebook."""

@final
class Quarter:
    """One quarter hour of a settlement."""

    @property
    def quarter(self) -> datetime:
        """The quarter hour's start, UTC."""
    @property
    def kwh(self) -> Decimal:
        """Lost energy, kWh, exact."""
    @property
    def rounded_kwh(self) -> Decimal:
        """Lost energy, kWh, rounded as it is exchanged."""
    @property
    def binding(self) -> str:
        """The term that bound the result, e.g. ``rated_cap``."""
    @property
    def bound_kw(self) -> Decimal:
        """The binding term's value, kW."""
    @property
    def limit_kw(self) -> Decimal:
        """The limit ``P_lim``, kW."""
    @property
    def cut_kwh(self) -> Decimal:
        """What the grid location's connection cap cut, kWh."""
    @property
    def terms(self) -> list[tuple[str, Decimal]]:
        """Every term of the minimum, in the text's order: ``(binding, kW)``."""
    @property
    def chapter(self) -> str:
        """The rule's chapter of BilAReM."""

@final
class Comparison:
    """Where two settlements of the same measure differ; ``str()`` is the report."""

    @property
    def agrees(self) -> bool:
        """No difference, nothing missing on either side."""
    @property
    def clearing_threshold_reached(self) -> bool:
        """``|theirs - ours| ≥ 100 kWh``: worth a clearing (Rahmendokument 6.1.5, a draft)."""
    @property
    def differences(self) -> list[Difference]:
        """Quarter hours on both sides with different values."""
    @property
    def missing_theirs(self) -> list[datetime]:
        """Our quarter hours they did not send."""
    @property
    def missing_ours(self) -> list[tuple[datetime, Decimal]]:
        """Their quarter hours outside our settlement, with their kWh."""
    @property
    def ours_total_kwh(self) -> Decimal:
        """Our total, kWh."""
    @property
    def theirs_total_kwh(self) -> Decimal:
        """Their total, kWh, rounded per quarter hour."""
    @property
    def total_difference_kwh(self) -> Decimal:
        """``theirs - ours``, kWh."""
    def records(self) -> list[dict[str, Any]]:
        """One mapping per differing quarter hour."""
    def to_dict(self) -> dict[str, Any]:
        """Everything, as the command's ``--json`` writes it."""
    def _repr_html_(self) -> str:
        """The differences, in a notebook."""

@final
class Difference:
    """One quarter hour on which the two sides differ after rounding."""

    @property
    def quarter(self) -> datetime:
        """The quarter hour's start, UTC."""
    @property
    def ours_kwh(self) -> Decimal:
        """Ours, kWh, rounded."""
    @property
    def theirs_kwh(self) -> Decimal:
        """Theirs, kWh, rounded."""
    @property
    def difference_kwh(self) -> Decimal:
        """``theirs - ours``, kWh."""
    @property
    def binding(self) -> str:
        """Our binding term: where to look first."""

@final
class CsvProblem:
    """One problem in a CSV text, by place; it never repeats the text found there."""

    def __hash__(self) -> int: ...
    @property
    def line(self) -> int:
        """The line, from 1."""
    @property
    def field(self) -> int:
        """The field, from 1; 0 for the line as a whole."""
    @property
    def column(self) -> str | None:
        """The column, where known."""
    @property
    def problem(self) -> str:
        """What is wrong."""

class Error(ValueError):
    """A refusal; the message names the rule and the remedy."""

    chapter: str | None
    """The chapter of BilAReM the refusal rests on, e.g. ``3.2.1``."""
    remedy: str | None
    """What the text offers instead, or what to fix."""

class CsvError(Error):
    """A CSV text with problems."""

    problems: tuple[CsvProblem, ...]
    """All of them, by line and field."""
