//! The `bilarem` command (005-data-contract): it prints what the library returns and
//! exits 0, 1 or 2.
#![cfg(feature = "cli")]
#![allow(clippy::disallowed_types, clippy::disallowed_methods, reason = "runs the binary")]

use std::io::Write as _;
use std::process::{Command, Output, Stdio};

use bilarem::settlement::{Dialect, rows_from_csv};
use bilarem::{Case, Settlement};

fn bilarem(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bilarem"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn ours() -> Settlement {
    let mut case: Case = serde_json::from_str(include_str!("../examples/data/case.json")).unwrap();
    case.rows = rows_from_csv(include_str!("../examples/data/rows.csv")).unwrap();
    case.settle().unwrap()
}

const CASE: &str = "examples/data/case.json";
const ROWS: &str = "examples/data/rows.csv";

/// 005-data-contract/SR-006: the trace, CSV and JSON are the library's, unchanged.
#[test]
fn sr_006_settle_prints_the_library_output() {
    let s = ours();
    let out = bilarem(&["settle", CASE, "--rows", ROWS], "");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), format!("{s}\n")));
    let out = bilarem(&["settle", CASE, "--rows", ROWS, "--csv-de"], "");
    assert_eq!(text(&out.stdout), s.to_csv(Dialect::German));
    let out = bilarem(&["settle", CASE, "--rows", ROWS, "--csv"], "");
    assert_eq!(text(&out.stdout), s.to_csv(Dialect::English));
    let out = bilarem(&["settle", CASE, "--rows", "-", "--json"], include_str!("../examples/data/rows.csv"));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["total_kwh"], "1297.50");
}

/// 005-data-contract/SR-006: compare exits 1 on differences, 0 on agreement.
#[test]
fn sr_006_compare_exits_like_diff() {
    let out = bilarem(&["compare", CASE, "examples/data/theirs.csv", "--rows", ROWS], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).starts_with("Differ by +37.500 kWh"), "{}", text(&out.stdout));
    let same = ours().to_csv(Dialect::German);
    let out = bilarem(&["compare", CASE, "-", "--rows", ROWS], &same);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

/// 005-data-contract/SR-006: errors go to standard error with the remedy, exit 2.
#[test]
fn sr_006_errors_exit_2() {
    let out = bilarem(&["settle", CASE], "");
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("bilarem: 4 problems in the rows"));
    assert!(text(&out.stderr).contains("Remedy:"));
    for args in
        [&["settle"][..], &["settle", "missing.json"], &["frobnicate", CASE], &["settle", CASE, "--nope"]]
    {
        let out = bilarem(args, "");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    let out = bilarem(&["settle", "-", "--rows", "-"], include_str!("../examples/data/case.json"));
    assert_eq!(text(&out.stderr), "bilarem: standard input can be read only once\n");
    // 008-free-threaded-python/SR-003, 009-strict-json/SR-003: an unknown field name that
    // would clear the terminal.
    let hostile = r#"{"measure":{"start":"2026-07-14T10:00+02:00","end":"2026-07-14T11:00+02:00","direction":"negative"},"plant":{"kind":"wind_onshore","rated_kw":"3000"},"method":"simplified","fo\u001b[2J\no":1}"#;
    let out = bilarem(&["settle", "-"], hostile);
    assert_eq!(out.status.code(), Some(2));
    let stderr = text(&out.stderr);
    assert!(stderr.contains(r"fo\u{1b}[2J\u{a}o"), "{stderr}");
    assert!(!stderr.trim_end().chars().any(char::is_control), "{stderr}");
    let out = bilarem(&["--help"], "");
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stdout).contains("bilarem compare <case.json> <theirs.csv>"));
}
