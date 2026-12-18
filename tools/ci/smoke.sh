#!/usr/bin/env bash
# Starts the built app with --smoke-test and checks its report.
# Usage: tools/ci/smoke.sh [launcher...] <path to the app binary>
#   e.g. tools/ci/smoke.sh xvfb-run -a target/release/boardit-app
# The app opens its real window, checks itself and exits: 0 when every check passed.
# It ends itself with an error if the interface does not report within 90 s.
set -uo pipefail

out="${RUNNER_TEMP:-/tmp}/boardit-smoke.txt"
rm -f "$out"
export BOARDIT_SMOKE_OUT="$out"

"$@" --smoke-test
code=$?

if [ ! -s "$out" ]; then
  echo "::error title=Smoke test::the app exited with $code and wrote no report"
  exit 1
fi
node "$(dirname "$0")/smoke-report.mjs" "$out"
report=$?
if [ "$code" -ne 0 ] || [ "$report" -ne 0 ]; then
  echo "::error title=Smoke test::the app exited with $code"
  exit 1
fi
