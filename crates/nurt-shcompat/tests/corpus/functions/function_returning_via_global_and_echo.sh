get() { RESULT="value from $1"; }
get a
echo "$RESULT"
say() { echo "output $1"; }
v=$(say b)
echo "[$v]"
