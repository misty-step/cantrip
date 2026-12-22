set -u; P=target/debug/probe
go(){ for m in carbon kit kit2; do seq "$2" | xargs -P "$1" -I{} "$P" $m; done > out.$3 2>&1
 echo "== $3"; for m in carbon kit kit2; do echo "$m ok=$(grep -c "^$m OK" out.$3) fail=$(grep -c "^$m FAIL" out.$3) panic=$(grep -c "^$m PANIC" out.$3)"; done; grep -c UNEQUAL out.$3; grep -h -A2 panicked out.$3 | head -30; grep UNEQUAL out.$3 | head -3 ; }
go 8 400 idle-parallel
for i in 1 2 3 4 5 6 7 8; do yes > /dev/null & done
go 6 300 busy; kill $(jobs -p) 2>/dev/null; true
