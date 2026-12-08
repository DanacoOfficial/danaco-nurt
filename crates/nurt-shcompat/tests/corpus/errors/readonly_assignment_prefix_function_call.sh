readonly r=1
f() { echo "in f"; }
r=2 f
echo "after $?"
