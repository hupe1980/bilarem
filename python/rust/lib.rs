//! The Python package `bilarem`: `settle` and `compare` over the case format of the
//! `bilarem` command (<https://hupe1980.github.io/bilarem/docs/data/>), with `Decimal` and
//! `datetime` in and out. The package and its stubs are `python/bilarem`.

use bilarem::settlement::{
    CLEARING_THRESHOLD_KWH, Comparison as Compared, CsvProblem as Problem, Dialect, Difference as Diff,
    SettledQuarter, lost_energy_from_csv, rows_from_csv,
};
use bilarem::{Case, QuarterHour, Row};
use pyo3::create_exception;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyMapping, PyString, PyTuple, PyType};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;

create_exception!(
    bilarem,
    Error,
    PyValueError,
    "A refusal: the message names the rule and the remedy; `chapter` and `remedy` give both as data."
);
create_exception!(
    bilarem,
    CsvError,
    Error,
    "A CSV text with problems: all of them in `problems`, by line and field."
);

static DECIMAL: PyOnceLock<Py<PyType>> = PyOnceLock::new();
static DATETIME: PyOnceLock<Py<PyType>> = PyOnceLock::new();

/// Settle one measure; `case` is the JSON case as a mapping, `rows` CSV text, a data frame
/// or row mappings, added to the case's rows.
#[pyfunction]
#[pyo3(signature = (case, rows = None))]
fn settle(py: Python<'_>, case: &Bound<'_, PyAny>, rows: Option<&Bound<'_, PyAny>>) -> PyResult<Settlement> {
    let mut case: Case = serde_json::from_value(to_json(case)?).map_err(|e| shape("case", &e))?;
    if let Some(rows) = rows {
        case.rows.extend(read_rows(rows)?);
    }
    py.detach(move || case.settle()).map(Settlement).map_err(|e| error(py, &e))
}

/// Compare with the other party's lost energy: CSV text, a data frame, or quarter hour → kWh.
#[pyfunction]
fn compare(
    py: Python<'_>,
    settlement: &Bound<'_, Settlement>,
    theirs: &Bound<'_, PyAny>,
) -> PyResult<Comparison> {
    let theirs = read_theirs(theirs)?;
    bilarem::compare(&settlement.get().0, &theirs).map(Comparison).map_err(|e| error(py, &e))
}

/// The reimbursement of one quarter hour in the forecast model (BK8-26-001-A 2), €:
/// `lost_kwh` ÷ 1000 × (72.5 % ID-AEP + 27.5 % reBAP + 1.35 €/MWh), signed, unrounded.
#[pyfunction]
#[pyo3(signature = (quarter, lost_kwh, *, id_aep, rebap))]
fn reimbursement<'py>(
    py: Python<'py>,
    quarter: &Bound<'py, PyAny>,
    lost_kwh: &Bound<'py, PyAny>,
    id_aep: &Bound<'py, PyAny>,
    rebap: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let read = |v: &Bound<'py, PyAny>, place: &str| -> PyResult<Decimal> {
        serde_json::from_value(to_json(v)?).map_err(|e| shape(place, &e))
    };
    let quarter: QuarterHour = serde_json::from_value(to_json(quarter)?).map_err(|e| shape("quarter", &e))?;
    let prices = bilarem::balancing::Prices {
        id_aep_eur_mwh: read(id_aep, "id_aep")?,
        rebap_eur_mwh: read(rebap, "rebap")?,
    };
    let eur = bilarem::balancing::reimbursement(quarter, read(lost_kwh, "lost_kwh")?, prices)
        .map_err(|e| error(py, &e))?;
    decimal(py, eur)
}

/// The lost energy of one TR for one measure.
#[pyclass(frozen, eq, module = "bilarem")]
#[derive(PartialEq)]
struct Settlement(bilarem::Settlement);

#[pymethods]
impl Settlement {
    /// Σ of the rounded quarter hours, kWh.
    #[getter]
    fn total_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.total_kwh())
    }

    /// The method, e.g. `simplified`.
    #[getter]
    fn method(&self) -> String {
        text(&self.0.method())
    }

    /// The method's chapter of BilAReM, e.g. `3.2.2.2`.
    #[getter]
    fn chapter(&self) -> String {
        text(&self.0.chapter())
    }

    /// `negative` or `positive`.
    #[getter]
    fn direction(&self) -> String {
        text(&self.0.measure().direction())
    }

    /// The first quarter hour's start, UTC.
    #[getter]
    fn start<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        instant(py, &self.0.measure().start())
    }

    /// The last quarter hour's end, UTC.
    #[getter]
    fn end<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        instant(py, &self.0.measure().end())
    }

    /// Every quarter hour of the measure, in order.
    #[getter]
    fn quarters(&self) -> Vec<Quarter> {
        self.0.quarters().iter().cloned().map(Quarter).collect()
    }

    /// One mapping per quarter hour, the columns of `to_csv`: `pandas.DataFrame(s.records())`.
    fn records<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let records = self
            .0
            .quarters()
            .iter()
            .map(|q| {
                let d = PyDict::new(py);
                d.set_item("quarter_hour", instant(py, &q.quarter)?)?;
                d.set_item("binding", text(&q.result.binding()))?;
                d.set_item("bound_kw", decimal(py, q.result.bound_kw())?)?;
                d.set_item("limit_kw", decimal(py, q.result.limit_kw())?)?;
                d.set_item("cut_kwh", decimal(py, q.cut_kwh)?)?;
                d.set_item("lost_energy_kwh", decimal(py, q.rounded_kwh())?)?;
                Ok(d)
            })
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, records)
    }

    /// Everything, as the command's `--json` writes it, with `Decimal` and `datetime`.
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        dict(py, &self.0)
    }

    /// The CSV the other party gets: English, or German Excel with `german=True`.
    #[pyo3(signature = (*, german = false))]
    fn to_csv(&self, german: bool) -> String {
        self.0.to_csv(if german { Dialect::German } else { Dialect::English })
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    /// The trace, in a notebook.
    fn _repr_html_(&self) -> String {
        html(&self.0.to_string())
    }

    fn __repr__(&self) -> String {
        format!("<Settlement {}, {} kWh>", self.method(), self.0.total_kwh())
    }
}

/// One quarter hour of a settlement.
#[pyclass(frozen, eq, module = "bilarem")]
#[derive(PartialEq)]
struct Quarter(SettledQuarter);

#[pymethods]
impl Quarter {
    /// The quarter hour's start, UTC.
    #[getter]
    fn quarter<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        instant(py, &self.0.quarter)
    }

    /// Lost energy, kWh, exact.
    #[getter]
    fn kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.kwh())
    }

    /// Lost energy, kWh, rounded as it is exchanged.
    #[getter]
    fn rounded_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.rounded_kwh())
    }

    /// The term that bound the result, e.g. `rated_cap`.
    #[getter]
    fn binding(&self) -> String {
        text(&self.0.result.binding())
    }

    /// The binding term's value, kW.
    #[getter]
    fn bound_kw<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.result.bound_kw())
    }

    /// The limit `P_lim`, kW.
    #[getter]
    fn limit_kw<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.result.limit_kw())
    }

    /// What the grid location's connection cap cut, kWh.
    #[getter]
    fn cut_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.cut_kwh)
    }

    /// Every term of the minimum, in the text's order: `(binding, kW)`.
    #[getter]
    fn terms<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyTuple>>> {
        self.0
            .result
            .terms()
            .iter()
            .map(|t| PyTuple::new(py, [text(&t.binding).into_pyobject(py)?.into_any(), decimal(py, t.kw)?]))
            .collect()
    }

    /// The rule's chapter of BilAReM.
    #[getter]
    fn chapter(&self) -> String {
        text(&self.0.result.chapter())
    }

    fn __repr__(&self) -> String {
        format!("<Quarter {}, {}, {} kWh>", text(&self.0.quarter), self.binding(), self.0.rounded_kwh())
    }
}

/// Where two settlements of the same measure differ.
#[pyclass(frozen, eq, module = "bilarem")]
#[derive(PartialEq)]
struct Comparison(Compared);

#[pymethods]
impl Comparison {
    /// No difference, nothing missing on either side.
    #[getter]
    fn agrees(&self) -> bool {
        self.0.agrees()
    }

    /// `|theirs − ours| ≥ 100 kWh`: worth a clearing (Rahmendokument 6.1.5, a draft).
    #[getter]
    fn clearing_threshold_reached(&self) -> bool {
        self.0.clearing_threshold_reached()
    }

    /// Quarter hours on both sides with different values.
    #[getter]
    fn differences(&self) -> Vec<Difference> {
        self.0.differences.iter().copied().map(Difference).collect()
    }

    /// Our quarter hours they did not send.
    #[getter]
    fn missing_theirs<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.0.missing_theirs.iter().map(|q| instant(py, q)).collect()
    }

    /// Their quarter hours outside our settlement, with their kWh.
    #[getter]
    fn missing_ours<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyTuple>>> {
        self.0
            .missing_ours
            .iter()
            .map(|(q, kwh)| PyTuple::new(py, [instant(py, q)?, decimal(py, *kwh)?]))
            .collect()
    }

    /// Our total, kWh.
    #[getter]
    fn ours_total_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.ours_total_kwh)
    }

    /// Their total, kWh, rounded per quarter hour.
    #[getter]
    fn theirs_total_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.theirs_total_kwh)
    }

    /// `theirs − ours`, kWh.
    #[getter]
    fn total_difference_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.total_difference_kwh)
    }

    /// One mapping per differing quarter hour: `pandas.DataFrame(c.records())`.
    fn records<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let records = self
            .0
            .differences
            .iter()
            .map(|d| {
                let r = PyDict::new(py);
                r.set_item("quarter_hour", instant(py, &d.quarter)?)?;
                r.set_item("ours_kwh", decimal(py, d.ours_kwh)?)?;
                r.set_item("theirs_kwh", decimal(py, d.theirs_kwh)?)?;
                r.set_item("difference_kwh", decimal(py, d.difference_kwh)?)?;
                r.set_item("binding", text(&d.binding))?;
                Ok(r)
            })
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, records)
    }

    /// Everything, as the command's `--json` writes it, with `Decimal` and `datetime`.
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        dict(py, &self.0)
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    /// The differences, in a notebook.
    fn _repr_html_(&self) -> String {
        html(&self.0.to_string())
    }

    fn __repr__(&self) -> String {
        format!(
            "<Comparison {}, {} kWh apart>",
            if self.0.agrees() { "agrees" } else { "differs" },
            self.0.total_difference_kwh
        )
    }
}

/// One quarter hour on which the two sides differ after rounding.
#[pyclass(frozen, eq, module = "bilarem")]
#[derive(PartialEq)]
struct Difference(Diff);

#[pymethods]
impl Difference {
    /// The quarter hour's start, UTC.
    #[getter]
    fn quarter<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        instant(py, &self.0.quarter)
    }

    /// Ours, kWh, rounded.
    #[getter]
    fn ours_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.ours_kwh)
    }

    /// Theirs, kWh, rounded.
    #[getter]
    fn theirs_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.theirs_kwh)
    }

    /// `theirs − ours`, kWh.
    #[getter]
    fn difference_kwh<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal(py, self.0.difference_kwh)
    }

    /// Our binding term: where to look first.
    #[getter]
    fn binding(&self) -> String {
        text(&self.0.binding)
    }

    fn __repr__(&self) -> String {
        format!("<Difference {}, {} kWh>", text(&self.0.quarter), self.0.difference_kwh)
    }
}

/// One problem in a CSV text, by place; it never repeats the text found there.
#[pyclass(frozen, eq, hash, module = "bilarem")]
#[derive(PartialEq, Hash)]
struct CsvProblem(Problem);

#[pymethods]
impl CsvProblem {
    /// The line, from 1.
    #[getter]
    const fn line(&self) -> usize {
        self.0.line
    }

    /// The field, from 1; 0 for the line as a whole.
    #[getter]
    const fn field(&self) -> usize {
        self.0.field
    }

    /// The column, where known.
    #[getter]
    const fn column(&self) -> Option<&'static str> {
        self.0.column
    }

    /// What is wrong.
    #[getter]
    const fn problem(&self) -> &'static str {
        self.0.problem
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let column = match self.0.column {
            Some(c) => PyString::new(py, c).repr()?.to_string(),
            None => "None".to_owned(),
        };
        let problem = PyString::new(py, self.0.problem).repr()?;
        Ok(format!(
            "CsvProblem(line={}, field={}, column={column}, problem={problem})",
            self.0.line, self.0.field
        ))
    }
}

/// Rows: CSV text, a pandas or polars data frame, or row mappings in the JSON format.
fn read_rows(rows: &Bound<'_, PyAny>) -> PyResult<Vec<Row>> {
    if let Some(csv) = csv_text(rows)? {
        return rows_from_csv(&csv).map_err(|e| error(rows.py(), &e));
    }
    rows.try_iter()?
        .enumerate()
        .map(|(i, row)| serde_json::from_value(to_json(&row?)?).map_err(|e| shape(&format!("rows[{i}]"), &e)))
        .collect()
}

/// Theirs: CSV text, a data frame, or pairs of quarter hour and kWh (a mapping or a
/// pandas series).
fn read_theirs(theirs: &Bound<'_, PyAny>) -> PyResult<Vec<(QuarterHour, Decimal)>> {
    let py = theirs.py();
    if let Some(csv) = csv_text(theirs)? {
        return lost_energy_from_csv(&csv).map_err(|e| error(py, &e));
    }
    let pairs = if theirs.hasattr("items")? { theirs.call_method0("items")? } else { theirs.clone() };
    pairs
        .try_iter()?
        .map(|pair| {
            let (quarter, kwh): (Bound<'_, PyAny>, Bound<'_, PyAny>) = pair?.extract()?;
            let quarter =
                serde_json::from_value(to_json(&quarter)?).map_err(|e| shape("theirs: quarter hour", &e))?;
            let kwh = serde_json::from_value(to_json(&kwh)?).map_err(|e| shape("theirs: kWh", &e))?;
            Ok((quarter, kwh))
        })
        .collect()
}

/// CSV text from a string, a pandas data frame (`to_csv`) or a polars one (`write_csv`).
fn csv_text(v: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if let Ok(s) = v.cast::<PyString>() {
        return Ok(Some(s.to_str()?.to_owned()));
    }
    let csv = if v.hasattr("columns")? && v.hasattr("to_csv")? {
        let kwargs = PyDict::new(v.py());
        kwargs.set_item("index", false)?;
        v.call_method("to_csv", (), Some(&kwargs))?
    } else if v.hasattr("write_csv")? {
        v.call_method0("write_csv")?
    } else {
        return Ok(None);
    };
    Ok(Some(csv.extract()?))
}

/// A Python value as JSON for the case format. Numbers become strings, as the format
/// writes them: an `int` or `Decimal` exactly, a `float` as Python prints it; NaN and
/// `None` are absent. A `datetime` must know its offset.
fn to_json(v: &Bound<'_, PyAny>) -> PyResult<Value> {
    value(v, 0)
}

/// Deeper than any case (case → rows → row → limit is four), shallow enough that the
/// native stack never runs out.
const MAX_DEPTH: usize = 16;

fn value(v: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
    let py = v.py();
    if v.is_none() {
        return Ok(Value::Null);
    }
    if let Ok(b) = v.cast::<PyBool>() {
        return Ok(Value::Bool(b.is_true()));
    }
    if let Ok(s) = v.cast::<PyString>() {
        return Ok(Value::String(s.to_str()?.to_owned()));
    }
    if v.is_instance_of::<PyInt>() {
        return Ok(Value::String(v.str()?.to_str()?.to_owned()));
    }
    if v.is_instance_of::<PyFloat>() {
        return float(py, v.extract()?);
    }
    if v.is_instance(DECIMAL.import(py, "decimal", "Decimal")?)? {
        if !v.call_method0("is_finite")?.is_truthy()? {
            return Err(Error::new_err("a Decimal that is NaN or infinite: pass a finite number"));
        }
        return Ok(Value::String(v.call_method1("__format__", ("f",))?.extract()?));
    }
    if v.is_instance(DATETIME.import(py, "datetime", "datetime")?)? {
        if v.call_method0("utcoffset")?.is_none() {
            return Err(PyTypeError::new_err(
                "a naive datetime: give it its zone, e.g. .replace(tzinfo=ZoneInfo(\"Europe/Berlin\")) \
                 or a pandas column's .dt.tz_localize(\"Europe/Berlin\")",
            ));
        }
        return Ok(Value::String(v.call_method0("isoformat")?.extract()?));
    }
    let nested =
        v.cast::<PyMapping>().is_ok() || v.is_instance_of::<PyList>() || v.is_instance_of::<PyTuple>();
    if nested && depth >= MAX_DEPTH {
        return Err(Error::new_err(format!(
            "a value nested deeper than {MAX_DEPTH} levels: the case format uses four (https://hupe1980.github.io/bilarem/docs/data/)"
        )));
    }
    let depth = depth.saturating_add(1);
    if let Ok(m) = v.cast::<PyMapping>() {
        let mut out = serde_json::Map::new();
        for item in m.items()?.try_iter()? {
            let (k, x): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item?.extract()?;
            let k: String = k.extract().map_err(|_| PyTypeError::new_err("mapping keys must be str"))?;
            out.insert(k, value(&x, depth)?);
        }
        return Ok(Value::Object(out));
    }
    if v.is_instance_of::<PyList>() || v.is_instance_of::<PyTuple>() {
        return v.try_iter()?.map(|x| value(&x?, depth)).collect::<PyResult<Vec<_>>>().map(Value::Array);
    }
    // NumPy scalars and the like.
    if v.hasattr("__index__")? {
        return Ok(Value::String(v.call_method0("__index__")?.str()?.to_str()?.to_owned()));
    }
    if v.hasattr("__float__")? {
        return float(py, v.call_method0("__float__")?.extract()?);
    }
    Err(PyTypeError::new_err(format!("cannot read a {} as a bilarem value", v.get_type().name()?)))
}

fn float(py: Python<'_>, f: f64) -> PyResult<Value> {
    if f.is_nan() {
        return Ok(Value::Null);
    }
    if f.is_infinite() {
        return Err(Error::new_err("an infinite float: pass a finite number"));
    }
    Ok(Value::String(PyFloat::new(py, f).repr()?.to_str()?.to_owned()))
}

/// A serialized value as Python: decimals as `Decimal`, instants as `datetime`.
fn dict<'py>(py: Python<'py>, value: &impl Serialize) -> PyResult<Bound<'py, PyAny>> {
    let value = serde_json::to_value(value).map_err(|e| Error::new_err(e.to_string()))?;
    to_py(py, "", &value)
}

fn to_py<'py>(py: Python<'py>, key: &str, v: &Value) -> PyResult<Bound<'py, PyAny>> {
    Ok(match v {
        Value::Null => py.None().into_bound(py),
        Value::Bool(b) => PyBool::new(py, *b).to_owned().into_any(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.into_pyobject(py)?.into_any(),
            None => n.as_f64().unwrap_or(f64::NAN).into_pyobject(py)?.into_any(),
        },
        // A chapter such as `3.1` is a name, not a number.
        Value::String(s) if key != "chapter" && is_decimal(s) => {
            DECIMAL.import(py, "decimal", "Decimal")?.call1((s,))?
        }
        Value::String(s) if is_instant(s) => {
            DATETIME.import(py, "datetime", "datetime")?.call_method1("fromisoformat", (s,))?
        }
        Value::String(s) => PyString::new(py, s).into_any(),
        Value::Array(a) => {
            PyList::new(py, a.iter().map(|x| to_py(py, key, x)).collect::<PyResult<Vec<_>>>()?)?.into_any()
        }
        Value::Object(o) => {
            let d = PyDict::new(py);
            for (k, x) in o {
                d.set_item(k, to_py(py, k, x)?)?;
            }
            d.into_any()
        }
    })
}

fn is_decimal(s: &str) -> bool {
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let s = s.strip_prefix('-').unwrap_or(s);
    match s.split_once('.') {
        Some((int, frac)) => digits(int) && digits(frac),
        None => digits(s),
    }
}

/// `2026-07-14T08:00:00Z`, as an instant serializes.
fn is_instant(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 20 && b.get(4) == Some(&b'-') && b.get(10) == Some(&b'T') && s.ends_with('Z')
}

fn decimal(py: Python<'_>, d: Decimal) -> PyResult<Bound<'_, PyAny>> {
    DECIMAL.import(py, "decimal", "Decimal")?.call1((d.to_string(),))
}

fn instant<'py>(py: Python<'py>, x: &impl Serialize) -> PyResult<Bound<'py, PyAny>> {
    DATETIME.import(py, "datetime", "datetime")?.call_method1("fromisoformat", (text(x),))
}

/// The name a value serializes to, e.g. `simplified` or `3.2.2.2`.
fn text(x: &impl Serialize) -> String {
    match serde_json::to_value(x) {
        Ok(Value::String(s)) => s,
        Ok(other) => other.to_string(),
        Err(e) => e.to_string(),
    }
}

/// A case, row or value of the wrong shape.
/// Text as an HTML `<pre>`, escaped.
fn html(text: &str) -> String {
    let mut out = String::from("<pre>");
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out.push_str("</pre>");
    out
}

fn shape(place: &str, e: &serde_json::Error) -> PyErr {
    // serde quotes the caller's text (an unknown field, a bad variant): no control
    // character of it reaches a log or a terminal.
    let mut quoted = String::new();
    for c in e.to_string().chars() {
        if c.is_control() {
            quoted.extend(c.escape_unicode());
        } else {
            quoted.push(c);
        }
    }
    Error::new_err(format!("{place}: {quoted} (https://hupe1980.github.io/bilarem/docs/data/)"))
}

/// A library error as `bilarem.Error` or `bilarem.CsvError`, with its data.
fn error(py: Python<'_>, e: &bilarem::Error) -> PyErr {
    let err = match e {
        bilarem::Error::Csv { .. } => CsvError::new_err(e.to_string()),
        _ => Error::new_err(e.to_string()),
    };
    let annotate = || -> PyResult<()> {
        let v = err.value(py);
        v.setattr("chapter", e.chapter().map(|c| text(&c)))?;
        v.setattr("remedy", e.remedy())?;
        if let bilarem::Error::Csv { problems } = e {
            v.setattr("problems", PyTuple::new(py, problems.iter().copied().map(CsvProblem))?)?;
        }
        Ok(())
    };
    match annotate() {
        Ok(()) => err,
        Err(other) => other,
    }
}

/// Lost energy (Ausfallarbeit) of Redispatch 2.0 after BilAReM (BNetzA BK6-23-241).
#[pymodule]
#[pyo3(name = "_native")]
fn python_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("CLEARING_THRESHOLD_KWH", decimal(py, CLEARING_THRESHOLD_KWH)?)?;
    m.add_function(wrap_pyfunction!(settle, m)?)?;
    m.add_function(wrap_pyfunction!(compare, m)?)?;
    m.add_function(wrap_pyfunction!(reimbursement, m)?)?;
    m.add_class::<Settlement>()?;
    m.add_class::<Quarter>()?;
    m.add_class::<Comparison>()?;
    m.add_class::<Difference>()?;
    m.add_class::<CsvProblem>()?;
    let error = py.get_type::<Error>();
    error.setattr("chapter", py.None())?;
    error.setattr("remedy", py.None())?;
    m.add("Error", error)?;
    let csv = py.get_type::<CsvError>();
    csv.setattr("problems", PyTuple::empty(py))?;
    m.add("CsvError", csv)?;
    Ok(())
}
