[[ 5 -eq 5.0 ]] 2>&1; echo $?
a=10 b=9
[[ $a -gt $b ]] && echo gt
[[ a -gt b ]] 2>&1; echo $?
[[ '1+1' -eq 2 ]]; echo $?
