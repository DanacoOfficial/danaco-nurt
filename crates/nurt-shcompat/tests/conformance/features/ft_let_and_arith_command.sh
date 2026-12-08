let 'x=3+4' 'y=x*2'; echo $x $y
let '0'; echo $?
let '1'; echo $?
((x == 7)) && echo seven
((y = x > 5 ? 1 : 0)); echo $y
((1 + 1)); echo $?
(( z++ )); echo "$z $?"
