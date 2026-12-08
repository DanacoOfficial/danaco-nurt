readonly r=1
f() { r=2; echo "f continues"; }
f
echo "rc=$?"
