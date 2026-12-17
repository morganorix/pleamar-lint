#!/bin/sh
# Every check of the crate: format, clippy without warning, tests, documentation links, cargo-deny.
# Low priority and two jobs: the machine has 7.6 GB of memory.
set -e
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=2
nice -n 19 cargo fmt --check
nice -n 19 cargo clippy --all-targets -- -D warnings
nice -n 19 cargo test
# Documentation links (private items included): a renamed item must not stay cited.
RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links" nice -n 19 cargo doc --no-deps --document-private-items
nice -n 19 "$HOME/.cargo/bin/cargo-deny" check
