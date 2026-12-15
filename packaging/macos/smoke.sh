#!/bin/bash
set -euo pipefail

[[ -x "${BANCHA_CLI:?Set BANCHA_CLI to the packaged executable}" ]]
tmp=$(mktemp -d)
export HOME="$tmp"
cleanup() {
  "$BANCHA_CLI" power off >/dev/null 2>&1 || true
  rm -rf "$tmp"
}
trap cleanup EXIT

check() {
  local expected=$1
  shift
  local output
  output=$("$BANCHA_CLI" "$@")
  [[ "$output" == "$expected" ]] || {
    printf 'Expected: %s\nActual:   %s\n' "$expected" "$output" >&2
    exit 1
  }
}

check 'power=off screen=off keep-screen=on remaining=-' status
check 'power=off screen=off keep-screen=off remaining=-' settings screen off
check 'power=on screen=off keep-screen=off remaining=forever' power on
check 'power=on screen=off keep-screen=off remaining=forever' status
# Query the actual system service, not just Bancha's state.
assertions=$(pmset -g assertions)
grep -F 'Bancha: awake' <<< "$assertions"
check 'power=off screen=off keep-screen=off remaining=-' power off

check 'power=off screen=off keep-screen=on remaining=-' settings screen on
check 'power=on screen=on keep-screen=on remaining=3s' power on 3s
assertions=$(pmset -g assertions)
grep -F 'Bancha: screen' <<< "$assertions"
sleep 4
check 'power=off screen=off keep-screen=on remaining=-' status
check 'power=on screen=on keep-screen=on remaining=3s' power on
check 'power=off screen=off keep-screen=on remaining=-' power off
if pmset -g assertions | grep -Eq 'Bancha: (awake|screen)'; then
  echo "Bancha did not release its assertions, or another instance was already active." >&2
  exit 1
fi
