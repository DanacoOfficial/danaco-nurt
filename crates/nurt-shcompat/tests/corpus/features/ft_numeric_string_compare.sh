[ 10 -gt 9 ] && echo num_gt
[ 10 \> 9 ] || echo str_lt
[[ 10 > 9 ]] || echo str_lt2
[ "a" \< "b" ] && echo lt
[ 010 -eq 8 ] 2>&1; echo "rc=$?"
[[ 010 -eq 8 ]]; echo "rc=$?"
[ 1 -eq 1.0 ] 2>&1 | head -1
