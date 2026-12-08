a=5
[[ $a -eq 5 && $a -lt 10 ]] && echo num
[[ $a == 5 ]] && echo str
[[ "$a" = "5" ]] && echo eq
[[ a != b ]] && echo ne
[[ -z $unset ]] && echo z
[[ -n "x" ]] && echo n
[[ ( 1 -eq 1 || 1 -eq 2 ) && ! 1 -eq 2 ]] && echo grp
[[ abc == a* && abc != *d ]] && echo glob
[[ "a b" == a\ b ]] && echo esc
[[ 1 -lt 2 ]] && [[ 2 -gt 1 ]] && echo chain
[[ x == x ]]; echo $?
[[ '' ]]; echo $?
[[ -n ]]; echo $?
