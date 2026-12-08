touch 'a b' "c'd" 'e"f' '$x'
for f in *; do printf '[%s]' "$f"; done; echo
printf '%s\n' *  | sort | head -4
ls -1 | wc -l | tr -d ' '
for f in 'a b' "c'd"; do [ -e "$f" ] && echo "exists: $f"; done
