#!/usr/bin/env bash
# Keeps the evidence claims in STATUS.md, FEATURE_MATRIX.md and README.md honest against the
# real-window UI evidence workflow (DoD slice F11).
#  1. Every ui-evidence scenario file these docs cite (`<x><n>-....json`) exists under
#     apps/desktop/e2e/scenarios/ and is run by a UI_SCENARIO step of .github/workflows/ui-evidence.yml.
#  2. Every STATUS.md row labelled "CI + real-window verified" cites at least one scenario file.
#  3. README.md's "<N> scenarios drive the app in a real window" equals the number of UI_SCENARIO steps.
#  4. Hardware validation stays apart from software status (M9.9, ADR-0075): STATUS.md has a
#     "Hardware and manufacturing validation" table whose labels are not fabricated /
#     fabricated, not tested / bench-tested, and any label but "not fabricated" cites an
#     existing docs/hardware-evidence/ file.
#  5. No capability-table row of STATUS.md carries a hardware label.
# Usage: bash scripts/check-status-evidence.sh
set -euo pipefail
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
wf="$repo/.github/workflows/ui-evidence.yml"
dir="$repo/apps/desktop/e2e/scenarios"
fail=0
err() { echo "check-status-evidence: $*" >&2; fail=1; }

run="$(sed -nE 's#^ +UI_SCENARIO: scenarios/([a-z0-9-]+\.json) *$#\1#p' "$wf" | sort -u)"
[ -n "$run" ] || err "no UI_SCENARIO step found in $wf"

for doc in STATUS.md FEATURE_MATRIX.md README.md; do
  for s in $(grep -oE '\b[a-z][0-9]+-[a-z0-9-]+\.json\b' "$repo/$doc" | sort -u); do
    [ -f "$dir/$s" ] || err "$doc cites $s, which is not in apps/desktop/e2e/scenarios/"
    grep -qxF "$s" <<<"$run" || err "$doc cites $s, which no UI_SCENARIO step of ui-evidence.yml runs"
  done
done

while IFS= read -r row; do
  grep -qE '\b[a-z][0-9]+-[a-z0-9-]+\.json\b' <<<"$row" \
    || err "STATUS.md row labelled CI + real-window verified cites no scenario: ${row:0:80}"
done < <(grep -E '^\| [^|]+ \| CI \+ real-window verified' "$repo/STATUS.md" || true)

# Rows (header dropped; the |---| separator never matches) of the STATUS.md table under heading $1.
table_rows() {
  awk -v h="## $1" '$0 == h {on=1; next} on && /^## / {on=0} on && /^\| /' "$repo/STATUS.md" | tail -n +2
}
hw="$(table_rows 'Hardware and manufacturing validation')"
[ -n "$hw" ] || err "STATUS.md has no rows under '## Hardware and manufacturing validation'"
while IFS= read -r row; do
  [ -n "$row" ] || continue
  label="$(awk -F'|' '{gsub(/^ +| +$/, "", $3); print $3}' <<<"$row")"
  case "$label" in
    "not fabricated") ;;
    "fabricated, not tested" | "bench-tested")
      ev="$(grep -oE 'docs/hardware-evidence/[A-Za-z0-9._/-]+' <<<"$row" | head -1 || true)"
      if [ -z "$ev" ] || [ ! -f "$repo/$ev" ]; then
        err "STATUS.md hardware row '$label' cites no existing docs/hardware-evidence/ file: ${row:0:80}"
      fi
      ;;
    *) err "STATUS.md hardware row label '$label' is not: not fabricated / fabricated, not tested / bench-tested" ;;
  esac
done <<<"$hw"
while IFS= read -r row; do
  label="$(awk -F'|' '{print $3}' <<<"$row")"
  if grep -qiE 'fabricated|bench-tested|hardware-validated|prototype-validated' <<<"$label"; then
    err "STATUS.md capability row carries a hardware label (use the hardware table): ${row:0:80}"
  fi
done < <(table_rows 'Capability labels')

n="$(grep -c '^ *UI_SCENARIO: ' "$wf" || true)"
claim="$(tr '\n' ' ' <"$repo/README.md" | grep -oE '[0-9]+ scenarios drive +the app in a real window' | grep -oE '^[0-9]+' || true)"
[ "$claim" = "$n" ] || err "README.md says '${claim:-no count}' scenarios drive the app in a real window; ui-evidence.yml runs $n"

[ "$fail" -eq 0 ] && echo "check-status-evidence: ok ($n scenarios)"
exit "$fail"
