#!/usr/bin/env bash
# Tests for scripts/golden-names.sh, over invented captures.
set -euo pipefail
script="$(cd "$(dirname "$0")/.." && pwd)/golden-names.sh"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
expect() { # <name> <wanted exit> <file content>
  printf '%s\n' "$3" > "$tmp/capture"
  rc=0; out="$(bash "$script" "$tmp" 2>&1)" || rc=$?
  if [ "$rc" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1 (exit $rc)"; fail=1; fi
  if grep -q 'invented-page' <<<"$out"; then echo "FAIL $1 prints the name"; fail=1; fi
}
expect "an aggregate line passes"          0 'aa  12  api/pages/*'
expect "counts pass"                       0 '{"page_count": 12, "published": {"working": {"files": 3}}}'
expect "a page artefact path is refused"   1 '{"artifacts": ["api/pages/invented-page.json"]}'
expect "a concept path is refused"         1 '  "okf/concepts/invented-page.md",'
expect "a staged page is refused"          1 'bb  40  working/invented-page.md'
exit $fail
