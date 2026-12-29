#!/usr/bin/env bash
# Exercise a delayed stop and ownership checks without recording any audio.
set -euo pipefail
cd "$(dirname "$0")"
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
trap 'rm -rf -- "$XDG_RUNTIME_DIR"' EXIT
export PATH="$XDG_RUNTIME_DIR:$PATH"
cat > "$XDG_RUNTIME_DIR/cantrip" <<'FAKE'
#!/usr/bin/env bash
set -eu
cd "$XDG_RUNTIME_DIR"
case "$*" in
    'status --json') cat state ;;
    'meetings record --json')
        if [[ -f delayed ]]; then
            touch starting
            sleep .5
        fi
        echo '{"changed":true,"id":"memo"}'
        echo '{"meeting":{"state":"recording","id":"memo"}}' >state ;;
    'meetings stop --id memo --json')
        echo stop >>calls
        echo '{"status":"done"}'
        cp next state ;;
    *) echo "unexpected $*" >>calls; exit 1 ;;
esac
FAKE
chmod +x "$XDG_RUNTIME_DIR/cantrip"
ln -s /bin/true "$XDG_RUNTIME_DIR/notify-send"
state="$XDG_RUNTIME_DIR/state"
memo="$XDG_RUNTIME_DIR/cantrip-memo"
echo '{"meeting":{"state":"recording","id":"call"}}' >"$state"
./cantrip-memo
[[ ! -f "$XDG_RUNTIME_DIR/calls" && ! -f "$memo" ]]
echo '{"meeting":{"state":"idle"}}' >"$state"
./cantrip-memo
[[ $(<"$memo") == memo ]]
cp "$state" "$XDG_RUNTIME_DIR/next"
if ./cantrip-memo; then exit 1; fi
[[ $(<"$memo") == memo ]]
echo '{"meeting":{"state":"transcribing"}}' >"$XDG_RUNTIME_DIR/next"
./cantrip-memo
[[ ! -s "$memo" && $(wc -l <"$XDG_RUNTIME_DIR/calls") == 2 ]]
echo '{"meeting":{"state":"idle"}}' >"$state"
touch "$XDG_RUNTIME_DIR/delayed"
./cantrip-memo & first=$!
for _ in {1..100}; do
    if [[ -f "$XDG_RUNTIME_DIR/starting" ]]; then break; fi
    sleep .02
done
[[ -f "$XDG_RUNTIME_DIR/starting" ]]
./cantrip-memo
wait "$first"
[[ ! -s "$memo" && $(wc -l <"$XDG_RUNTIME_DIR/calls") == 3 ]]
echo 'Voice memo ownership, delayed stop and quick second press passed.'
