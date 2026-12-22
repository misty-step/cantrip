set -u; P=target/debug/probe
go(){ for m in carbon noread pool kit; do seq "$2" | xargs -P "$1" -I{} "$P" $m; done > out.$3 2>&1
 echo "== $3"; for m in carbon noread pool kit; do echo "$m ok=$(grep -c "^$m OK" out.$3) fail=$(grep -c "^$m FAIL" out.$3) panic=$(grep -c "^$m PANIC" out.$3)"; done; grep FAIL out.$3 | awk '!s[$1]++' ; }
go 1 60 idle-serial; go 8 200 idle-parallel
for i in 1 2 3 4 5 6 7 8; do yes > /dev/null & done
go 6 200 busy; kill $(jobs -p) 2>/dev/null; true
