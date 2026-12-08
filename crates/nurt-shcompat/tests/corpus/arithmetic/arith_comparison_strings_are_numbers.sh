echo $(( "3" )) 2>&1 | head -1
echo $((3 > 10)) $(( 3 < 10 ))
[ 3 -lt 10 ] && echo lt
[[ 3 < 10 ]] && echo strlt || echo strge
(( 3 < 10 )) && echo numlt
