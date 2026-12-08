[[ 1 -eq 1 && 2 -eq 2 ]] && echo and
[[ 1 -eq 2 || 2 -eq 2 ]] && echo or
[[ ! 1 -eq 2 ]] && echo not
[[ ( 1 -eq 1 || 1 -eq 2 ) && 3 -eq 3 ]] && echo group
[[ -n a && -n b || -n c ]] && echo prec
[[ -z a || -n b && -z c ]] ; echo "rc=$?"
