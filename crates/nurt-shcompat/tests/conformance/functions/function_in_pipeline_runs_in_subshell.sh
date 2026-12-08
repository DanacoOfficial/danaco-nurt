x=outer
f() { x=inner; echo "in f: $x"; }
f | cat
echo "after pipe: $x"
echo | f
echo "after right: $x"
