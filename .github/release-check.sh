#!/bin/sh
# Usage: release-check.sh TAG [ROOT]
# Fails unless TAG is `v<version of ROOT/Cargo.toml>` and ROOT/CHANGELOG.md has a section for that
# version; prints the text of that section (the notes of the release).
set -eu

fail() {
    echo "release-check.sh: $1" >&2
    exit 1
}

[ "$#" -ge 1 ] || fail "usage: release-check.sh TAG [ROOT]"
tag=$1
root=${2:-.}

# The `version` of the `[package]` table only.
version=$(awk '/^\[/ { package = ($0 == "[package]") }
    package && /^version[ \t]*=/ { split($0, part, "\""); print part[2]; exit }' "$root/Cargo.toml")
[ -n "$version" ] || fail "no version in Cargo.toml"
[ "$tag" = "v$version" ] || fail "tag $tag differs from v$version, the version of Cargo.toml"

# From `## [version]` to the next section or the link references.
notes=$(awk -v heading="## [$version]" '
    index($0, "## ") == 1 || /^\[[^]]*\]:/ { inside = (index($0, heading) == 1); next }
    inside' "$root/CHANGELOG.md")
[ -n "$(printf '%s' "$notes" | tr -d '[:space:]')" ] || fail "CHANGELOG.md has no section [$version] with a text"
printf '%s\n' "$notes"
