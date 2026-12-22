#!/bin/sh
# Every check of the crate: format, clippy without warning, tests, documentation links, cargo-deny.
# Low priority and two jobs: a build must not starve the rest of the session of memory.
set -e
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=2
# `tests/declared_reads.rs` needs it: without it the test would pass its turn and prove nothing.
command -v strace >/dev/null || { echo "verify.sh: strace is required (tests/declared_reads.rs)" >&2; exit 1; }
nice -n 19 cargo fmt --check
nice -n 19 cargo clippy --all-targets -- -D warnings
nice -n 19 cargo test
# Documentation links (private items included): a renamed item must not stay cited.
RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links" nice -n 19 cargo doc --no-deps --document-private-items
nice -n 19 "$HOME/.cargo/bin/cargo-deny" check
