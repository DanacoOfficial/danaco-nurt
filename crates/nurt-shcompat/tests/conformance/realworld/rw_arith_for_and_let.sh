for ((i=0, j=10; i<j; i+=3, j-=2)); do echo "$i $j"; done
let "a = 5" "b = a * 2" 'c = b % 3'
echo "$a $b $c"
let a++ ; echo $a
(( a > 5 )) && echo big
(( x = 3 > 2 ? 10 : 20 )); echo $x
echo $(( 2#101 + 8#17 + 0x1f ))
