#!/bin/sh
# Installs luau-lsp, luau-compile and ShellCheck into vendor/<platform>/, at the pinned versions and SHA-256.
# Refuses an archive whose fingerprint differs; does nothing when every tool is already in place.
# VENDOR_MIRROR replaces https://github.com (tests point it to a local folder with file://).
set -eu

LUAU_LSP_VERSION=1.71.0
LUAU_LSP_SHA256=8da6ed202c577bca5907ba40d43eb8f50c8807f427a866622c8831fdc11418c2
LUAU_VERSION=0.749
LUAU_SHA256=f568cabf32f3ab69ce164de023cc0a089027092395b03ac66ec7093570f11bc4
SHELLCHECK_VERSION=0.12.0
SHELLCHECK_SHA256=11b3672390576d2dc9d7172d52d51a90f917100b07e0f840a1a96bcc6bc9294e

fail() {
    echo "vendor/install.sh: $1" >&2
    exit 1
}

here=$(cd "$(dirname "$0")" && pwd)
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || fail "only linux-x86_64 is supported (found $(uname -s)-$(uname -m))"
target="$here/linux-x86_64"
site=${VENDOR_MIRROR:-https://github.com}
mkdir -p "$target"

work=$(mktemp -d "$target/.work.XXXXXX")
trap 'rm -rf "$work"' EXIT INT TERM

# install NAME VERSION SHA256 URL ARCHIVE-KIND PATH-IN-ARCHIVE
install_tool() {
    name=$1 version=$2 expected=$3 url=$4 kind=$5 inside=$6
    marker="$target/$name.sha256"
    if [ -x "$target/$name" ] && [ -f "$marker" ] && [ "$(cat "$marker")" = "$expected" ]; then
        echo "$name $version: already installed"
        return 0
    fi
    archive="$work/$name.archive"
    curl --fail --silent --show-error --location --output "$archive" "$url" || fail "$name: download failed ($url)"
    found=$(sha256sum "$archive" | cut -d ' ' -f 1)
    [ "$found" = "$expected" ] || fail "$name: fingerprint $found differs from the pinned $expected; nothing installed"
    mkdir "$work/$name.files"
    case $kind in
        zip) unzip -q -o "$archive" "$inside" -d "$work/$name.files" ;;
        tar) tar -xzf "$archive" -C "$work/$name.files" ;;
    esac
    [ -f "$work/$name.files/$inside" ] || fail "$name: $inside not found in the archive"
    chmod 755 "$work/$name.files/$inside"
    mv -f "$work/$name.files/$inside" "$target/$name"
    echo "$expected" > "$marker"
    echo "$name $version: installed"
}

install_tool luau-lsp "$LUAU_LSP_VERSION" "$LUAU_LSP_SHA256" \
    "$site/JohnnyMorganz/luau-lsp/releases/download/$LUAU_LSP_VERSION/luau-lsp-linux-x86_64.zip" zip luau-lsp
install_tool luau-compile "$LUAU_VERSION" "$LUAU_SHA256" \
    "$site/luau-lang/luau/releases/download/$LUAU_VERSION/luau-ubuntu.zip" zip luau-compile
install_tool shellcheck "$SHELLCHECK_VERSION" "$SHELLCHECK_SHA256" \
    "$site/koalaman/shellcheck/releases/download/v$SHELLCHECK_VERSION/shellcheck-v$SHELLCHECK_VERSION.linux.x86_64.tar.gz" \
    tar "shellcheck-v$SHELLCHECK_VERSION/shellcheck"
