#!/usr/bin/env bash
# Repository fixture safety is independent of what an installer includes.
set -euo pipefail
HERE=$(cd -- "$(dirname -- "$0")" && pwd -P)
SKILL=${1:-"$HERE/../../content/skills/bzr-weekly-status"}
WORK=$(mktemp -d)
trap 'chmod -R u+rwx "$WORK"; rm -r "$WORK"' EXIT
umask 077
cp -R "$SKILL" "$WORK/skill"
mkdir "$WORK/canary" "$WORK/bin"
printf keep >"$WORK/canary/sentinel"
printf '#!/bin/sh\nexit 1\n' >"$WORK/bin/mktemp"
chmod +x "$WORK/bin/mktemp"
allocation_exit=0
(
  cd "$WORK/canary"
  PATH="$WORK/bin:$PATH" sh "$WORK/skill/tests/run.sh"
) \
  >"$WORK/allocator.out" 2>"$WORK/allocator.err" || allocation_exit=$?
if [[ "$allocation_exit" -eq 0 || ! -f "$WORK/canary/sentinel" ]]; then
  printf 'failed fixture allocation did not preserve the caller directory\n' >&2
  exit 1
fi
# Extracted runtime programs need only be readable; the fixture must use interpreters.
chmod 0600 "$WORK/skill/scripts/"*.sh
(
  cd /
  sh "$WORK/skill/tests/run.sh"
)
printf 'reporting-fixture: allocation and interpreter bindings passed\n'
