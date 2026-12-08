f() { echo "v=$v"; }
v=temp f
echo "after: [$v]"
g() { v=changed; }
v=orig g
echo "after g: $v"
