//! The calculator on the bilarem site: `settle` and `compare` compiled to WebAssembly.
//!
//! Three exports and no imports, so the module can reach nothing outside its memory:
//! JavaScript calls [`input`] for a buffer, writes a JSON request into it, calls [`run`]
//! and reads [`output`] (UTF-8 JSON) of the returned length. The request carries the
//! form's values and the CSV texts; the response the trace, both CSVs and the
//! comparison, or the error with its remedy.

use std::cell::RefCell;

use bilarem::settlement::{Dialect, Plant, lost_energy_from_csv, rows_from_csv};
use bilarem::{Direction, Measure, Method, QuarterHour, compare, settle};

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Make room for a request of `len` bytes; JavaScript writes it at the address returned.
#[allow(unsafe_code, reason = "an unmangled export name is all the ABI needs")]
#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|buffer| {
        buffer.clear();
        buffer.resize(len, 0);
        buffer.as_mut_ptr()
    })
}

/// Answer the request in the input buffer; returns the length of the [`output`].
#[allow(unsafe_code, reason = "an unmangled export name is all the ABI needs")]
#[unsafe(no_mangle)]
pub extern "C" fn run() -> usize {
    let response = INPUT.with_borrow(|request| handle(request));
    OUTPUT.with_borrow_mut(|out| {
        *out = response;
        out.len()
    })
}

/// The address of the last response.
#[allow(unsafe_code, reason = "an unmangled export name is all the ABI needs")]
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|out| out.as_ptr())
}

/// What the form sends.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    plant: Plant,
    method: Method,
    start: String,
    end: String,
    direction: Direction,
    #[serde(default)]
    ramp_before: u32,
    #[serde(default)]
    ramp_after: u32,
    rows_csv: String,
    #[serde(default)]
    theirs_csv: String,
}

/// What the page shows.
#[derive(serde::Serialize, Default)]
struct Response {
    error: Option<String>,
    total_kwh: Option<String>,
    trace: String,
    csv_german: String,
    csv_english: String,
    comparison: Option<String>,
    agrees: Option<bool>,
}

/// One request, as JSON, to one response, as JSON.
#[must_use]
pub fn handle(request: &[u8]) -> String {
    let response =
        answer(request).unwrap_or_else(|error| Response { error: Some(error), ..Response::default() });
    serde_json::to_string(&response)
        .unwrap_or_else(|_| r#"{"error":"the response could not be written"}"#.to_owned())
}

/// An instruction's instant as the form takes it: RFC 3339 or Berlin local time, at any
/// minute.
fn instant(text: &str) -> bilarem::Result<jiff::Timestamp> {
    match text.parse::<QuarterHour>() {
        Ok(q) => Ok(q.start()),
        Err(bilarem::Error::MisalignedQuarterHour { instant }) => Ok(instant),
        Err(e) => Err(e),
    }
}

fn answer(request: &[u8]) -> Result<Response, String> {
    let r: Request = serde_json::from_slice(request).map_err(|e| format!("The form: {e}"))?;
    let start = instant(&r.start).map_err(|e| format!("Measure start: {e}"))?;
    let end = instant(&r.end).map_err(|e| format!("Measure end: {e}"))?;
    let measure = Measure::covering(start, end, r.direction)
        .and_then(|m| m.with_ramps(r.ramp_before, r.ramp_after))
        .map_err(|e| format!("Measure: {e}"))?;
    let rows = rows_from_csv(&r.rows_csv).map_err(|e| format!("Rows: {e}"))?;
    let s = settle(&measure, &r.plant, r.method, &rows).map_err(|e| e.to_string())?;
    let mut response = Response {
        error: None,
        total_kwh: Some(s.total_kwh().to_string()),
        trace: s.to_string(),
        csv_german: s.to_csv(Dialect::German),
        csv_english: s.to_csv(Dialect::English),
        comparison: None,
        agrees: None,
    };
    if !r.theirs_csv.trim().is_empty() {
        let theirs = lost_energy_from_csv(&r.theirs_csv).map_err(|e| format!("Their values: {e}"))?;
        let c = compare(&s, &theirs).map_err(|e| format!("Their values: {e}"))?;
        response.agrees = Some(c.agrees());
        response.comparison = Some(c.to_string());
    }
    Ok(response)
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    reason = "tests read the built module"
)]
mod tests {
    use super::*;

    fn request(theirs: &str) -> String {
        serde_json::json!({
            "plant": {"kind": "wind_onshore", "rated_kw": "3000"},
            "method": "simplified",
            "start": "14.07.2026 10:00",
            "end": "14.07.2026 11:00",
            "direction": "negative",
            "rows_csv": include_str!("../../examples/data/rows.csv"),
            "theirs_csv": theirs,
        })
        .to_string()
    }

    fn response(request: &str) -> serde_json::Value {
        serde_json::from_str(&handle(request.as_bytes())).unwrap()
    }

    /// 005-data-contract/SR-006: the page shows the library's trace and comparison.
    #[test]
    fn sr_006_the_readme_example_through_the_module() {
        let r = response(&request(include_str!("../../examples/data/theirs.csv")));
        assert_eq!(r["error"], serde_json::Value::Null);
        assert_eq!(r["total_kwh"], "1297.50");
        assert!(
            r["trace"]
                .as_str()
                .unwrap()
                .ends_with("Total                                                               1297.500")
        );
        assert!(r["csv_german"].as_str().unwrap().starts_with("Viertelstunde;"));
        assert_eq!(r["agrees"], false);
        assert!(r["comparison"].as_str().unwrap().starts_with("Differ by +37.500 kWh"));
    }

    /// 005-data-contract/SR-005: the page loads and connects to its own origin only, and
    /// the module imports nothing, so it can reach nothing outside its memory.
    #[test]
    fn sr_005_nothing_leaves_the_page() {
        let page = include_str!("../../site/templates/calculator.html");
        assert!(page.contains(
            "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'"
        ));
        let script = include_str!("../../site/static/calculator.js");
        assert_eq!(script.matches("fetch(").count(), 1, "one fetch: the module");
        assert!(
            script.contains("fetch(MODULE)") && !script.contains("innerHTML") && !script.contains("http")
        );

        // `just test` builds the module first and names it; elsewhere this part is skipped.
        let Some(path) = std::env::var_os("BILAREM_WASM") else { return };
        let module = std::fs::read(path).unwrap();
        assert_eq!(module.get(..4), Some(&b"\0asm"[..]));
        let mut i = 8;
        while let Some(&id) = module.get(i) {
            assert_ne!(id, 2, "the module has an import section");
            let (mut size, mut shift) = (0usize, 0);
            i += 1;
            loop {
                let b = module[i];
                i += 1;
                size |= usize::from(b & 0x7f) << shift;
                shift += 7;
                if b < 0x80 {
                    break;
                }
            }
            i += size;
        }
    }

    #[test]
    fn the_abi_round_trips() {
        let req = request("");
        let ptr = input(req.len());
        INPUT.with_borrow_mut(|b| b.copy_from_slice(req.as_bytes()));
        assert_eq!(ptr, INPUT.with_borrow_mut(|b| b.as_mut_ptr()));
        let len = run();
        let out = OUTPUT.with_borrow(Clone::clone);
        assert_eq!((len, output()), (out.len(), OUTPUT.with_borrow(|o| o.as_ptr())));
        assert!(out.contains("\"total_kwh\":\"1297.50\""));
        assert!(out.contains("\"comparison\":null"));
    }

    #[test]
    fn instructions_cover_whole_quarter_hours() {
        let r = response(
            &request("")
                .replace("14.07.2026 10:00", "14.07.2026 10:07")
                .replace("14.07.2026 11:00", "14.07.2026 10:52"),
        );
        assert_eq!(r["total_kwh"], "1297.50");
    }

    #[test]
    fn errors_carry_their_remedy() {
        let r = response(&request("").replace("14.07.2026 10:00", "25.10.2026 02:15"));
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .starts_with("Measure start: 2026-10-25T02:15:00 occurs twice in Berlin")
        );
        let r = response(&request("").replace("2026-07-14 10:15,600", "2026-07-14 10:15,6.0.0"));
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .starts_with("Rows: 1 problem in the CSV: line 7, field 2 (actual_kw): not a number.")
        );
        let r = response("not json");
        assert!(r["error"].as_str().unwrap().starts_with("The form:"));
        let r = response(&request("x\n"));
        assert!(r["error"].as_str().unwrap().starts_with("Their values: 2 problems"));
    }
}
