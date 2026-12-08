readonly r=1
f() { local r=2; echo "local ok $r"; }
f
echo "after $?"
