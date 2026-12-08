let x=5 y=x*2 'z = x + y'
echo $x $y $z
let "a = 1 << 4"
echo $a
let 0; echo $?
let 1; echo $?
let 'q = 3 > 2'; echo $q $?
