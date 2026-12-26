#!/usr/bin/env bash
set -eu
baseline="$1"
measured="$2"
limit="${PERF_LIMIT_PERCENT:-3}"
failed=0
while read -r name expected; do
  actual=$(awk -v name="$name" '$1 == name { print $2 }' "$measured")
  if [ -z "$actual" ]; then
    echo "perf: $name was not measured"
    failed=1
    continue
  fi
  change=$(awk -v a="$actual" -v e="$expected" 'BEGIN { printf "%+.2f", (a - e) * 100 / e }')
  echo "perf: $name $actual instructions, baseline $expected ($change%)"
  if awk -v a="$actual" -v e="$expected" -v l="$limit" 'BEGIN { exit !(a > e * (1 + l / 100)) }'; then
    echo "perf: $name is more than $limit% slower than the baseline"
    failed=1
  fi
done < "$baseline"
if [ "$failed" -ne 0 ]; then
  echo "perf: if the change is intended, run: nix build .#perf-counts && cp result perf/baseline"
fi
exit "$failed"
