#!/usr/bin/env bash
# Check the actual release window. Rune's --snap flag is for developer builds.
set -euo pipefail
app=$(realpath "$1")
work=$(mktemp -d)
export HOME="$work" XDG_RUNTIME_DIR="$work/runtime" XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data"
export HEX_APPLICATION_SUPPORT_DIR="$work/support" ALSA_CONFIG_PATH="$work/alsa.conf"
export CANTRIP_OFFLINE=1 HEX_NO_AUDIO=1
unset WAYLAND_DISPLAY
mkdir -m 700 "$XDG_RUNTIME_DIR" "$HEX_APPLICATION_SUPPORT_DIR"
printf '{"enable_on_launch":false,"sound_effects":false}\n' > "$HEX_APPLICATION_SUPPORT_DIR/settings.json"
echo '# No physical inputs' > "$ALSA_CONFIG_PATH"

timeout 30s xvfb-run -a dbus-run-session -- bash -eu -o pipefail -s -- "$app" <<'X11'
"$1" app &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
until xwininfo -name Cantrip -stats 2>/dev/null | grep -F 'Map State: IsViewable' >/dev/null; do
  kill -0 "$pid"
  sleep 0.1
done
"$1" status >/dev/null
kill -0 "$pid"
echo 'Cantrip opened a visible X11 window and answered status.'
X11
