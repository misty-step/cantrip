#!/usr/bin/env bash
# Real Linux CLI and service; no desktop portal, user bus or microphone.
set -euo pipefail

script=$(realpath "$0")
cd "$(dirname "$script")/.."
bin="${1:-target/debug/cantrip}"
if [[ ${2:-} != isolated ]]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    env -i HOME="$work" PATH="$PATH" xvfb-run -a bash "$script" "$bin" isolated
    exit
fi
export XDG_CONFIG_HOME="$HOME/config" XDG_DATA_HOME="$HOME/data" XDG_RUNTIME_DIR="$HOME/runtime"
export HEX_AUDIO_FIXTURE="$PWD/site/cantrip/review.wav" HEX_NO_AUDIO=1 CANTRIP_OFFLINE=1
export DBUS_SESSION_BUS_ADDRESS="unix:path=$HOME/missing"
mkdir -m 700 "$HOME/bin" "$XDG_RUNTIME_DIR"
export PATH="$HOME/bin:$PATH"
cat > "$HOME/bin/systemctl" <<'STUB'
#!/bin/sh
case "$*" in
    "--user is-active --quiet graphical-session.target") test -f "$HOME/active";;
    "--user daemon-reload") exit 0;;
    *) exit 1;;
esac
STUB
chmod +x "$HOME/bin/systemctl"

"$bin" cloud config --init >/dev/null
"$bin" cloud config >/dev/null
"$bin" service >"$HOME/app.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for i in {1..100}; do
    if "$bin" status --json >/dev/null 2>&1; then break; fi
    sleep .1
done
"$bin" status --json | jq -e 'type == "object"' >/dev/null
entry="$XDG_CONFIG_HOME/autostart/io.mistystep.cantrip.desktop"
unit="$XDG_CONFIG_HOME/systemd/user/io.mistystep.cantrip-login.service"
wants="$XDG_CONFIG_HOME/systemd/user/graphical-session.target.wants/io.mistystep.cantrip-login.service"

"$bin" launch-at-login on
"$bin" launch-at-login | grep -F 'on (XDG autostart)'
grep -q 'X-Cantrip-Managed=true' "$entry"
test ! -e "$unit"
"$bin" launch-at-login off
test ! -e "$entry"

touch "$HOME/active"
"$bin" launch-at-login on
"$bin" launch-at-login | grep -F 'on (systemd user session)'
test -L "$wants"
grep -q ' service$' "$unit"
test ! -e "$entry"
"$bin" launch-at-login on
"$bin" launch-at-login off
test ! -e "$unit"
test ! -L "$wants"

echo 'Name=Custom' > "$entry"
if "$bin" launch-at-login off >/dev/null 2>&1; then exit 1; fi
grep -q Custom "$entry"
"$bin" quit
wait "$pid"
trap - EXIT
grep -q 'Cantrip instance ready' "$HOME/app.log"
grep -q 'Cantrip stopped' "$HOME/app.log"
if grep -Eq 'Hex instance ready|Hex stopped|hex annotate|No such interface.*Background' "$HOME/app.log"; then exit 1; fi
echo 'Cantrip Linux startup, identity, status and config passed.'
