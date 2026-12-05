//! `bilarem`: settle a measure and compare with the other party's values, from files.
//!
//! The I/O shell around the library: it reads the files named, calls `settle` and
//! `compare`, and prints what they return. Install with
//! `cargo install bilarem --features cli`.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the command is the I/O shell around the pure library"
)]

use std::io::{Read, Write as _};
use std::process::ExitCode;

use bilarem::settlement::{Dialect, lost_energy_from_csv, rows_from_csv};
use bilarem::{Case, Settlement, compare};

const USAGE: &str = "\
Settle a redispatch measure after BilAReM, and compare with the other party's values.

Usage:
  bilarem settle <case.json> [--rows <rows.csv>] [--csv | --csv-de | --json]
  bilarem compare <case.json> <theirs.csv> [--rows <rows.csv>] [--json]

  case.json   measure, plant, method and optionally rows (https://hupe1980.github.io/bilarem/docs/data/)
  rows.csv    rows as CSV, added to the case's rows
  theirs.csv  the other party's lost energy per quarter hour, e.g. their CSV export
  -           standard input, for one of the files

Output: the trace (default), CSV (English or German Excel) or JSON.
Exit status: 0 settled or the values agree, 1 the values differ, 2 an error.
";

/// Larger files are refused: a year of quarter hours is about 2 MiB.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

enum Output {
    Trace,
    Csv(Dialect),
    Json,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok((text, code)) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(text.as_bytes()).and_then(|()| out.flush()).is_err() {
                return ExitCode::from(2);
            }
            code
        }
        Err(message) => {
            eprintln!("bilarem: {}", escaped(&message));
            ExitCode::from(2)
        }
    }
}

/// The message with control characters escaped: a field name from the caller's file can
/// carry terminal sequences.
fn escaped(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        if c.is_control() {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

fn run(args: &[String]) -> Result<(String, ExitCode), String> {
    let mut positional = Vec::new();
    let mut rows_path = None;
    let mut output = Output::Trace;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok((USAGE.to_owned(), ExitCode::SUCCESS)),
            "-V" | "--version" => {
                return Ok((format!("bilarem {}\n", env!("CARGO_PKG_VERSION")), ExitCode::SUCCESS));
            }
            "--rows" => rows_path = Some(it.next().ok_or("--rows needs a file")?.as_str()),
            "--csv" => output = Output::Csv(Dialect::English),
            "--csv-de" => output = Output::Csv(Dialect::German),
            "--json" => output = Output::Json,
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}\n\n{USAGE}")),
            _ => positional.push(arg.as_str()),
        }
    }
    let mut stdin_used = false;
    match positional.as_slice() {
        ["settle", case] => {
            let s = settle(case, rows_path, &mut stdin_used)?;
            let text = match output {
                Output::Trace => format!("{s}\n"),
                Output::Csv(dialect) => s.to_csv(dialect),
                Output::Json => json(&s)?,
            };
            Ok((text, ExitCode::SUCCESS))
        }
        ["compare", case, theirs] => {
            let s = settle(case, rows_path, &mut stdin_used)?;
            let values = lost_energy_from_csv(&read(theirs, &mut stdin_used)?)
                .map_err(|e| format!("{theirs}: {e}"))?;
            let c = compare(&s, &values).map_err(|e| format!("{theirs}: {e}"))?;
            let text = match output {
                Output::Json => json(&c)?,
                _ => format!("{c}\n"),
            };
            Ok((text, if c.agrees() { ExitCode::SUCCESS } else { ExitCode::from(1) }))
        }
        [] => Ok((USAGE.to_owned(), ExitCode::from(2))),
        _ => Err(format!("unexpected arguments\n\n{USAGE}")),
    }
}

fn settle(case_path: &str, rows_path: Option<&str>, stdin_used: &mut bool) -> Result<Settlement, String> {
    let mut case: Case =
        serde_json::from_str(&read(case_path, stdin_used)?).map_err(|e| format!("{case_path}: {e}"))?;
    if let Some(path) = rows_path {
        let rows = rows_from_csv(&read(path, stdin_used)?).map_err(|e| format!("{path}: {e}"))?;
        case.rows.extend(rows);
    }
    case.settle().map_err(|e| e.to_string())
}

fn json(value: &impl serde::Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(value).map(|s| s + "\n").map_err(|e| e.to_string())
}

/// A file, or standard input for `-` (once); at most [`MAX_BYTES`].
fn read(path: &str, stdin_used: &mut bool) -> Result<String, String> {
    let mut text = String::new();
    let read = if path == "-" {
        if std::mem::replace(stdin_used, true) {
            return Err("standard input can be read only once".to_owned());
        }
        std::io::stdin().lock().take(MAX_BYTES.saturating_add(1)).read_to_string(&mut text)
    } else {
        std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES.saturating_add(1)).read_to_string(&mut text))
    };
    let n = read.map_err(|e| format!("{path}: {e}"))?;
    if u64::try_from(n).unwrap_or(u64::MAX) > MAX_BYTES {
        return Err(format!("{path}: larger than 64 MiB"));
    }
    Ok(text)
}
