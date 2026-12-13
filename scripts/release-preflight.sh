#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Checks that the source tree is ready to be released as TAG; used by
# .github/workflows/release.yml (first job) and scripts/release-local.sh.
#
#   scripts/release-preflight.sh TAG      e.g. scripts/release-preflight.sh v0.1.0
#
# - TAG is "v" + [workspace.package] version in Cargo.toml (discgym --version prints it);
# - CHANGELOG.md has a "## [X.Y.Z]" section for it.
set -eu
cd "$(dirname "$0")/.."

[ $# -eq 1 ] || { echo "usage: $0 TAG" >&2; exit 64; }
tag="$1"
version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
fail=0

case "$version" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "release-preflight: no [workspace.package] version in Cargo.toml (found '$version')" >&2; exit 1 ;;
esac

if [ "$tag" = "v$version" ]; then
  echo "release-preflight: tag $tag matches Cargo.toml version $version"
else
  echo "release-preflight: tag $tag does not match Cargo.toml version $version (expected v$version)" >&2
  fail=1
fi

if awk -v h="## [$version]" 'index($0, h) == 1 && (length($0) == length(h) || substr($0, length(h) + 1, 1) == " ") { f = 1 }
    END { exit !f }' CHANGELOG.md; then
  echo "release-preflight: CHANGELOG.md has a section ## [$version]"
else
  echo "release-preflight: CHANGELOG.md has no section \"## [$version]\" (Keep a Changelog: ## [$version] - YYYY-MM-DD)" >&2
  fail=1
fi

exit "$fail"
