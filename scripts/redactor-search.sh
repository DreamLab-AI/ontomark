#!/usr/bin/env bash
# redactor-search.sh: look for a page body that breaks the redactor, or for a
# text in which the last scan misses a private name beside a public slug.
#
#   bash scripts/redactor-search.sh [cases] [seed] [redactor|last-scan]
#                                    (default: 200000, random, redactor;
#                                    last-scan runs 5000 cases at least)
#
# `cargo test` runs the property in `redact/conservation.rs` over the same 2,000
# cases every time, so it finds nothing new, and so does the one in
# `check/private_names/crossing.rs`. This runs either over new ones. The seed
# is printed first: the same number of cases and seed give the same run. Every
# generated body is made of invented words, so the output holds no real page.
set -euo pipefail
cases="${1:-200000}"
seed="${2:-}"
[ -n "$seed" ] || seed="$(od -An -N6 -tu8 /dev/urandom | tr -d ' ')"
[[ "$cases" =~ ^[1-9][0-9]*$ && "$seed" =~ ^[0-9]+$ ]] || {
  echo "redactor-search: cases and seed are whole numbers" >&2
  exit 2
}
search="${3:-redactor}"
case "$search" in
  redactor) property=build::redact::conservation::no_word_outside_a_reference_is_lost_and_no_reference_survives ;;
  last-scan) property=check::private_names::crossing::the_scan_and_a_slow_count_agree_on_names_beside_slugs ;;
  *) echo "redactor-search: the third argument is redactor or last-scan" >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.."
echo "redactor-search: $search, $cases cases, seed $seed"
echo "redactor-search: to repeat: bash scripts/redactor-search.sh $cases $seed $search"
out="$(mktemp)"
trap 'rm -f "$out"' EXIT
ONTOMARK_CONSERVATION_CASES="$cases" PROPTEST_RNG_SEED="$seed" \
  cargo test --locked --release -p ontomark-compile --lib -- --exact "$property" 2>&1 | tee "$out"
# A renamed test would match nothing and pass.
grep -q '^test result: ok. 1 passed' "$out" || {
  echo "redactor-search: the property did not run" >&2
  exit 1
}
