x=1
v=$(x=2; echo $x)
echo "$x $v"
v=$(exit 3)
echo "rc=$?"
echo "$(exit 4)$?"
