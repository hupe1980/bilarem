# AGENTS.md

Guidance for coding agents (and people) working in this repository.

## What this is

`bilarem`: lost energy (Ausfallarbeit) of Redispatch 2.0 after BilAReM (BNetzA
BK6-23-241) as exact, total functions, and a measure settled in one call. The library has
no I/O and no clock. Around it: the `bilarem` command (`src/bin`, feature `cli`), the
site's calculator (`web/`, the library compiled to WebAssembly) and the Python package
(`python/`, a Cargo workspace of its own: PyO3 in `python/rust`, the package and its
stubs in `python/src/bilarem`). The weather and physics behind `P_theo` and `G_i` are
the `renewables` crate's; message exchange is mako's.

## Commands

| Command | What it does |
|---|---|
| `just doctor` | lists missing tools with the command that installs them |
| `just demo` | settles and compares the README example from `examples/data` |
| `just test` | all Rust tests with and without features, the calculator module included |
| `just python` | the Python package in `python/.venv`: fmt, clippy, deny, ruff, mypy, stubtest, pytest; its wheels, the free-threaded ones tested on 3.14t and 3.15t (needs `uv`) |
| `just lint` | clippy with warnings denied, the library's purity rules included |
| `just fmt` | formats |
| `just ci` | everything CI gates on: fmt, lint, test, python, oracle, docs, wasm, package, deny |
| `just msrv` | the suite on Rust 1.85 |
| `just mutants -f <file>` | mutation testing of a file; excluded mutants and why in `.cargo/mutants.toml` |
| `just site` | builds the calculator and serves the site (needs `zola`) |

## Rules

- **The text is the specification.** Every rule cites its chapter of BilAReM; a quote is
  verbatim from the decision of 7 May 2026. A rule from a draft (Rahmendokument,
  BK8-26-001) says it is a draft. Where the text allows two readings, the caller chooses
  and `site/content/docs/readings.md` names both. Never invent a citation.
- **Exact and total.** `rust_decimal` with `checked_*`, never `f64`; no `unwrap`,
  `expect`, indexing or unchecked arithmetic in the library (Clippy denies them). Rules do
  not round; `round_kwh` is the one rounding.
- **Pure library.** No file, network, clock or environment in `src/` outside `src/bin`
  (`clippy.toml`). Time enters as instants; Berlin is compiled in.
- **Tested before claimed.** A rule has worked cases (`tests/worked_cases.rs`), the
  oracle (`tests/oracle/oracle.py`, Python `decimal`, written from the text) and
  properties. Every example on the site is a doctest (`src/lib.rs`, `mod site`); the
  Python ones run in `python/tests`.
- **English names, German aliases.** Identifiers are English; every German term is a
  `#[doc(alias)]` and in the glossary (`src/glossary.rs`, `site/content/docs/glossary.md`).
- **Errors explain.** An `Error` carries its data, names the chapter and states the remedy;
  it never echoes text from a caller's file.
- **Docs state current truth.** No history, no backlog in docs or comments; change goes in
  `CHANGELOG.md` under the version being worked on. Breaking changes are fine before 1.0.
  `site/static/llms.txt` is generated from the pages' front matter: `python3 site/llms.py`.
- **Knows no stack.** The published crate names no platform, contract or service.

## Never touch

- `tests/oracle/` expected values and `tests/worked_cases.rs` expectations to make a test
  pass: a disagreement is a finding, take it to the text.
- The version in `Cargo.toml`, tags and releases, unless asked to release.
- `concepts/`, `specs/` and `.specify/`: local planning, not part of the repository.
- Repository settings, environments and secrets.
