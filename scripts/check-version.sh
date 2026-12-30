#!/bin/sh
# Checks that a tag such as v0.2.0 names the version that package.json, Cargo.toml and both lock files have.
set -eu
cd "$(dirname "$0")/.."
version="${1#v}"
printf '%s\n' "$1" | grep -qxE 'v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?' || { echo "A tag looks like v1.2.3 or v1.2.3-beta.1, not $1." >&2; exit 1; }

check() {
  [ "$2" = "$version" ] || { echo "$1 has version $2, but the tag says $version." >&2; exit 1; }
}
in_cargo() { sed -n '/^name = "rushwork"$/{n;s/^version = "\(.*\)"$/\1/p;}' "$1"; }
check package.json "$(node -p 'require("./package.json").version')"
check package-lock.json "$(node -p 'require("./package-lock.json").version')"
check backend/Cargo.toml "$(in_cargo backend/Cargo.toml)"
check backend/Cargo.lock "$(in_cargo backend/Cargo.lock)"
echo "Version $version is the same everywhere."
