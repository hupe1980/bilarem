# bilarem — task runner (https://just.systems)
#
# `just` with no arguments lists every recipe.

set shell := ["bash", "-uc"]

# MSRV — read from `rust-version` in Cargo.toml, its one source.
msrv := `sed -n 's/^rust-version *= *"\(.*\)"/\1/p' Cargo.toml`

# 📋 List all recipes
default:
    @just --list

# 🩺 What is missing for `just ci`, with the command that installs it
doctor:
    #!/usr/bin/env bash
    missing=0
    need() { if ! eval "$2" >/dev/null 2>&1; then echo "missing: $1 → $3"; missing=1; fi; }
    need cargo "command -v cargo" "https://rustup.rs"
    need "wasm32 target" "rustup target list --installed | grep -qx wasm32-unknown-unknown" "rustup target add wasm32-unknown-unknown"
    need cargo-deny "command -v cargo-deny" "cargo install cargo-deny"
    need uv "command -v uv" "https://docs.astral.sh/uv (for just python)"
    need python3 "command -v python3" "your package manager (the oracle needs only the standard library)"
    need "MSRV {{ msrv }}" "rustup toolchain list | grep -q '^{{ msrv }}'" "rustup toolchain install {{ msrv }} (for just msrv)"
    need zola "command -v zola" "https://www.getzola.org (for just site)"
    [ "$missing" = 0 ] && echo "✅ everything just ci needs is installed"; exit 0

# 🎬 Settle and compare the README example from files, with the command
demo:
    cargo run -q --features cli -- settle examples/data/case.json --rows examples/data/rows.csv
    -cargo run -q --features cli -- compare examples/data/case.json examples/data/theirs.csv --rows examples/data/rows.csv

# ✅ The CI gate, exactly — CI's `gate` job runs `just ci`
ci: fmt-check lint test python oracle doc wasm package deny
    @echo "✅ all checks passed"

# 🎨 Format
fmt:
    cargo fmt --all

# 🎨 Fail if anything is unformatted
fmt-check:
    cargo fmt --all -- --check

# 📎 Clippy, warnings denied. The library: no panic, no I/O, no clock (clippy.toml).
lint:
    cargo clippy --lib -- -D warnings
    cargo clippy --lib --all-features -- -D warnings
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# 🧪 Tests with no and with all features, incl. doctests
test:
    cargo test
    cargo test --all-features
    cargo build --locked -p bilarem-web --target wasm32-unknown-unknown --profile wasm
    BILAREM_WASM={{ justfile_directory() }}/target/wasm32-unknown-unknown/wasm/bilarem_web.wasm cargo test -p bilarem-web

# 🐍 The Python package (its own Cargo workspace in python/): built into python/.venv,
#    linted, typed, its stubs and docs tested, its wheels and sdist checked, the
#    free-threaded wheels tested on 3.14t and 3.15t
[working-directory: 'python']
python:
    cargo fmt -- --check
    cargo clippy --locked --all-targets -- -D warnings
    cd .. && cargo deny --manifest-path python/Cargo.toml check
    uv venv -q --allow-existing --python 3.11
    uv pip install -q --group dev
    .venv/bin/maturin develop -q --uv
    .venv/bin/ruff format --check . && .venv/bin/ruff check .
    .venv/bin/mypy src/bilarem tests
    .venv/bin/python -m mypy.stubtest bilarem
    .venv/bin/pytest -q
    rm -rf target/dist && .venv/bin/maturin build -q -o target/dist && .venv/bin/maturin sdist -o target/dist
    uv python install -q 3.14t 3.15t
    .venv/bin/maturin build -q -o target/dist --features free-threaded -i "$(uv python find 3.14t)" -i "$(uv python find 3.15t)"
    BILAREM_DIST=target/dist .venv/bin/pytest -q tests/test_distribution.py
    for v in 3.14t 3.15t; do uv venv -q --allow-existing --python $v target/venv-$v && VIRTUAL_ENV=target/venv-$v uv pip install -q --reinstall --no-index --find-links target/dist bilarem && VIRTUAL_ENV=target/venv-$v uv pip install -q pytest hypothesis pandas && target/venv-$v/bin/python -m pytest -q -p no:cacheprovider tests; done

# 🧮 The independent recomputation (constitution IV): Python `decimal` from the text's formulas
oracle:
    python3 -I tests/oracle/oracle.py --check

# 📚 Docs with warnings denied, and llms.txt current
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
    python3 -I site/llms.py --check

# 🕸️ The browser target compiles, and the calculator's module builds
wasm:
    cargo check --lib --all-features --target wasm32-unknown-unknown
    cargo build --locked -p bilarem-web --target wasm32-unknown-unknown --profile wasm

# 🧮 The calculator's module, into the site
calculator: wasm
    cp target/wasm32-unknown-unknown/wasm/bilarem_web.wasm site/static/bilarem.wasm

# 🧬 Mutation testing, e.g. `just mutants -f src/settlement/read.rs` (needs cargo-mutants)
mutants *args:
    cargo mutants --features serde -j 4 {{ args }}

# 📦 Dry-run the crates.io package
package:
    cargo publish --dry-run --all-features --allow-dirty

# 🛡️ Advisories, licences, sources (needs `cargo install cargo-deny`)
deny:
    cargo deny check

# 🦀 The suite on the MSRV
msrv:
    RUSTUP_TOOLCHAIN={{ msrv }} cargo test --all-features

# 🌐 Serve the documentation site locally (needs `zola`)
site: calculator
    zola --root site serve

# 🌐 Build the site and validate every internal link
site-build:
    zola --root site check
    zola --root site build --force

# 🧹 Remove build artifacts
clean:
    cargo clean
    rm -rf site/public
