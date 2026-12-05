# bilarem — task runner (https://just.systems)
#
# `just` with no arguments lists every recipe.

set shell := ["bash", "-uc"]

# MSRV — read from `rust-version` in Cargo.toml, its one source.
msrv := `sed -n 's/^rust-version *= *"\(.*\)"/\1/p' Cargo.toml`

# 📋 List all recipes
default:
    @just --list

# ✅ The CI gate, exactly — CI's `gate` job runs `just ci`
ci: fmt-check lint test oracle doc wasm package deny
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

# 🧮 The independent recomputation (constitution IV): Python `decimal` from the text's formulas
oracle:
    python3 -I tests/oracle/oracle.py --check

# 📚 Docs with warnings denied
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features

# 🕸️ The browser target compiles, and the calculator's module builds
wasm:
    cargo check --lib --all-features --target wasm32-unknown-unknown
    cargo build --locked -p bilarem-web --target wasm32-unknown-unknown --profile wasm

# 🧮 The calculator's module, into the site
calculator: wasm
    cp target/wasm32-unknown-unknown/wasm/bilarem_web.wasm site/static/bilarem.wasm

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
