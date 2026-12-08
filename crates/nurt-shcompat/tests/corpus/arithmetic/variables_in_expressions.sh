a=3 b=4
echo $((a+b)) $((a*b)) $(( a*b + a )) $(($a+$b)) $((${a}0+1))
unset u
echo $((u)) $((u+1)) $((u++)) $u
e=
echo $((e+1))
s='1+2'
echo $((s*2))
n='abc'
echo $((n))
