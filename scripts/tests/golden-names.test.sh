#!/usr/bin/env bash
# Tests for scripts/golden-names.sh, over invented captures.
set -euo pipefail
script="$(cd "$(dirname "$0")/.." && pwd)/golden-names.sh"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
expect() { # <name> <wanted exit> <file content> [file name]
  rm -f "$tmp"/*
  printf '%s\n' "$3" > "$tmp/${4:-capture}"
  rc=0; out="$(bash "$script" "$tmp" 2>&1)" || rc=$?
  if [ "$rc" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1 (exit $rc)"; fail=1; fi
  if grep -q 'invented-page' <<<"$out"; then echo "FAIL $1 prints the name"; fail=1; fi
}
expect "an aggregate line passes"          0 'aa  12  api/pages/*'
expect "counts pass"                       0 '{"page_count": 12, "published": {"working": {"files": 3}}}'
expect "a page artefact path is refused"   1 '{"artifacts": ["api/pages/invented-page.json"]}'
expect "a concept path is refused"         1 '  "okf/concepts/invented-page.md",'
expect "a staged page is refused"          1 'bb  40  working/invented-page.md'
expect "a manifest is read"                1 'note=re-captured after working/invented-page moved' MANIFEST
expect "prose is read"                     1 'It failed on `knowledge/invented-page`.' README.md
expect "a script is read"                  1 'cp out/api/pages/invented-page.json x' capture.sh
expect "a name in another alphabet"        1 'pages/Énoncé invented-page'
expect "the asset store is not a page"     0 'working/assets -> ../assets, knowledge/assets a subset' MANIFEST
expect "a page called assets-something is" 1 'working/assets-invented-page.md'
exit $fail
