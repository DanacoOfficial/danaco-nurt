set -euo pipefail
cnt=0
for f in a b c; do cnt=$((cnt+1)); done
echo "cnt=$cnt"
grep -q zzz /dev/null || echo no_match
v=$(printf 'x\ny\n' | head -1)
echo "v=$v"
false | cat
echo not_reached
