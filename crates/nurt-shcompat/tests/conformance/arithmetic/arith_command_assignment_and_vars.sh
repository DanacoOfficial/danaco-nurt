(( a = 3, b = a * 2 ))
echo $a $b
(( a++, b-- ))
echo $a $b
(( c = a > b ? a : b ))
echo $c
if (( a < b )); then echo lt; else echo ge; fi
