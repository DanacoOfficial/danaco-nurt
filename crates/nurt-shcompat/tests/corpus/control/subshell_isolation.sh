x=1
( x=2; cd /; echo "in: $x $PWD" )
echo "out: $x"
( exit 3 ); echo "rc=$?"
(( y = 5 )); ( (( y = 6 )) ); echo $y
( set -e; false; echo no ); echo "rc=$?"
