set -u; P=target/debug/probe
for m in kit named; do seq 700 | xargs -P 8 -I{} "$P" $m > out.$m 2>&1
echo "== $m ok=$(grep -c "^$m OK" out.$m) fail=$(grep -c "^$m FAIL" out.$m) panic=$(grep -c "^$m PANIC" out.$m)"
echo "names $(grep -c ^NAME out.$m) distinct $(grep ^NAME out.$m | awk '{print $3,$4,$5,$6,$7}' | sort -u | wc -l)"; grep ^NAME out.$m | head -3; grep ^NAME out.$m | awk '{print $NF}' | sort | uniq -c
grep -h -A1 panicked out.$m | head -40; grep ^NAME out.$m | sed 's/ [0-9]*$//' | sort | uniq -d | head -5; done
