#!/usr/bin/env bash
# Prints the version that the checked out commit should get, such as 0.2.0, or nothing if it needs no release.
#
# - Third number: any change to what people run. Tests, workflows and the README are not part of that.
# - Second number: a new file in backend/migrations, because then the way back needs a backup.
# - The labels "release: minor" and "release: major" of a merged pull request ask for at least that step.
#
# Needs all tags, and for the labels `gh` with GH_TOKEN and GH_REPO.
set -euo pipefail

last=$(git tag --merged HEAD --sort=-version:refname | grep -xE 'v[0-9]+\.[0-9]+\.[0-9]+' | head -n 1 || true)
if [ -z "$last" ]; then
  echo 0.1.0
  exit 0
fi

labels=""
for commit in $(git rev-list --first-parent "$last..HEAD"); do
  labels+=$(gh api "repos/$GH_REPO/commits/$commit/pulls" --jq '.[].labels[].name')$'\n'
done

not_shipped=(
  '.agents/**' '.claude/**' '.github/**' 'backend/tests/**' 'docs/**' 'e2e/**' '*.md' '.git*' '.grype.yaml' '.prettier*'
  'docker/**/*.test.mjs' 'scripts/*.mjs' 'scripts/*-version.sh' 'backend/clippy.toml' 'backend/deny.toml'
  'components.json' 'docker-compose.yml' 'eslint.config.mjs' 'playwright.config.js'
)
shipped=$(git diff --name-only "$last" HEAD -- . "${not_shipped[@]/#/:(exclude,glob)}")
migrations=$(git diff --name-only --diff-filter=A "$last" HEAD -- backend/migrations)

IFS=. read -r major minor patch <<< "${last#v}"
if grep -qx 'release: major' <<< "$labels"; then
  next="$((major + 1)).0.0"
elif [ -n "$migrations" ] || grep -qx 'release: minor' <<< "$labels"; then
  next="$major.$((minor + 1)).0"
elif [ -n "$shipped" ]; then
  next="$major.$minor.$((patch + 1))"
else
  exit 0
fi

# Somebody started the release of an older commit again.
if git rev-parse --quiet --verify "refs/tags/v$next" > /dev/null; then
  echo "A newer commit is version $next already." >&2
  exit 1
fi
echo "$next"
