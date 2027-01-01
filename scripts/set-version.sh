#!/usr/bin/env bash
# Writes a version such as 0.2.0 into every file that names it. The release does this just before it builds the images.
# In the repository the version stays 0.0.0, so nobody has to change it.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$1
grep -qxE '[0-9]+\.[0-9]+\.[0-9]+' <<< "$version" || { echo "A version looks like 1.2.3, not $version." >&2; exit 1; }

npm version "$version" --no-git-tag-version --allow-same-version > /dev/null
sed -i '/^name = "rushwork"$/{n;s/^version = ".*"$/version = "'"$version"'"/}' backend/Cargo.toml backend/Cargo.lock
sed -i '1,/^  },$/s/^    "version": ".*"$/    "version": "'"$version"'"/' content/openapi.json

# sed says nothing when it finds nothing.
for file in package.json package-lock.json content/openapi.json; do
  grep -qE "^ {2,4}\"version\": \"$version\"" "$file" || { echo "$file did not get the version." >&2; exit 1; }
done
for file in backend/Cargo.toml backend/Cargo.lock; do
  grep -A 1 -x 'name = "rushwork"' "$file" | grep -qx "version = \"$version\"" || { echo "$file did not get the version." >&2; exit 1; }
done
