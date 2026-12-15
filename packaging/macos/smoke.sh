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

# Exercise the packaged CLI and a fresh helper using an isolated login profile.
check 'restore=off' settings restore
check 'restore=on' settings restore on
check 'power=on screen=on keep-screen=on remaining=forever' power on forever
config="$HOME/Library/Application Support/io.github.bigimattia.Bancha"
[[ $(cat "$config/restore-power") == forever ]]
check 'power=off screen=off keep-screen=on remaining=-' power off
[[ $(cat "$config/restore-power") == idle ]]
check 'restore=off' settings restore off

export HOME="$tmp/restart"
config="$HOME/Library/Application Support/io.github.bigimattia.Bancha"
mkdir -p "$config"
now=$(date +%s)
printf '%s\n' "$((now + 90))" > "$config/restore-power"
printf '3600\n' > "$config/last-duration"
check 'restore=on' settings restore
check 'power=off screen=off keep-screen=on remaining=-' status
restored=$("$BANCHA_CLI" power restore)
[[ "$restored" =~ ^power=on\ screen=on\ keep-screen=on\ remaining=([0-9]+)s$ ]]
remaining=${BASH_REMATCH[1]}
[[ "$remaining" -gt 0 && "$remaining" -le 90 ]]
[[ $(cat "$config/restore-power") == "$((now + 90))" ]]
[[ $(cat "$config/last-duration") == 3600 ]]
check 'power=off screen=off keep-screen=on remaining=-' power off
check 'power=off screen=off keep-screen=on remaining=-' power restore

export HOME="$tmp/expired"
config="$HOME/Library/Application Support/io.github.bigimattia.Bancha"
mkdir -p "$config"
printf '%s\n' "$((now - 1))" > "$config/restore-power"
check 'restore=on' settings restore
check 'power=off screen=off keep-screen=on remaining=-' power restore
