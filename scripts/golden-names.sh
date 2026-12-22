#!/usr/bin/env bash
# golden-names.sh: fail if a golden captured from a real corpus names a page.
#
# conformance/golden/ holds hashes and counts of builds of real vaults. A page
# that is public when a golden is captured can be made private later, so no page
# path may be stored: each directory of pages is one aggregate line (`api/pages/*`).
# A list of private names cannot be used here instead. Even hashed, it would let
# a reader test a guessed name against it.
#
#   bash scripts/golden-names.sh [dir]     (default: conformance/golden)
set -euo pipefail
dir="${1:-$(git rev-parse --show-toplevel)/conformance/golden}"
[ -d "$dir" ] || { echo "golden-names: no such directory: $dir" >&2; exit 2; }
# A directory of pages followed by anything but the aggregate `*`, in every file:
# captures, manifests, scripts and prose alike. `knowledge/assets` and
# `working/assets` are the asset store, not pages. grep -P for the look-aheads.
pattern='(?<![\w.-])(api/pages|api/markdown|okf/concepts|(publish/)?(pages|working|knowledge))/(?!assets(?![\w.-]))[^\s*"`|)<\\]'
rc=0
hits="$(cd "$dir" && grep -rcaP "$pattern" .)" || rc=$?
[ "$rc" -le 1 ] || { echo "golden-names: grep failed" >&2; exit 2; }
if hits="$(grep -v ':0$' <<<"$hits")"; then
  echo "error: a file beside the golden captures names a page (file:lines; the names are not printed):" >&2
  echo "$hits" >&2
  exit 1
fi
echo "ok: no file under the golden captures names a page"
