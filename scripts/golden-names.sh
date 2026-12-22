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
# A directory of pages followed by anything but the aggregate `*`. The scripts
# and prose in the directory describe these paths, so only captures are read.
pattern='(api/pages|api/markdown|okf/concepts|publish/(pages|working)|(^|[" ])(pages|working|knowledge))/[^*"[:space:]]'
if hits="$(grep -rEcI "$pattern" "$dir" --exclude='*.sh' --exclude='*.md' --exclude=MANIFEST | grep -v ':0$')"; then
  echo "error: a golden capture names pages (file:lines; the names are not printed):" >&2
  echo "$hits" >&2
  exit 1
fi
echo "ok: no golden capture names a page"
