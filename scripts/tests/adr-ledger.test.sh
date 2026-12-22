#!/usr/bin/env bash
# Tests for scripts/adr-ledger.sh: how it fails when the pinned checker cannot
# be had. The pinned source (Agentbox) went private on 19 December 2026 and the
# gate's only output was curl's "(22) ... 404", naming neither the checker, the
# pin nor the way out. The digest check is the control.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ledger="$here/../adr-ledger.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fail=0
check() { # name, condition result
  if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}

# An unreachable checker: a clear message naming URL, pin and the file:// way out.
url="file://$work/absent/adr-index-gen.js"
set +e
ADR_CHECKER_URL="$url" bash "$ledger" check >"$work/out" 2>"$work/err"
code=$?
set -e
check "an unreachable checker fails" "$([ "$code" -ne 0 ]; echo $?)"
check "the message says it could not fetch the ADR checker" "$(grep -q 'could not fetch the ADR checker' "$work/err"; echo $?)"
check "the message names the URL" "$(grep -qF "$url" "$work/err"; echo $?)"
check "the message names the pin" "$(grep -qE 'pinned at [^ ]+ commit [0-9a-f]{40}, sha256 [0-9a-f]{64}' "$work/err"; echo $?)"
check "the message gives the file:// way out" "$(grep -q 'ADR_CHECKER_URL=file://' "$work/err"; echo $?)"

# Control: a fetched file with the wrong digest is still refused as such.
printf 'process.exit(0);\n' >"$work/adr-index-gen.js"
set +e
ADR_CHECKER_URL="file://$work/adr-index-gen.js" bash "$ledger" check >"$work/out" 2>"$work/err"
code=$?
set -e
check "a wrong-digest checker fails" "$([ "$code" -ne 0 ]; echo $?)"
check "and says the digest does not match" "$(grep -q 'does not match the pinned sha256' "$work/err"; echo $?)"
check "and not that the fetch failed" "$(! grep -q 'could not fetch' "$work/err"; echo $?)"

exit "$fail"
