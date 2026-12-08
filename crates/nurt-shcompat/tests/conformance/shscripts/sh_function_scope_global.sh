x=outer
f() { x=inner; y=new; }
f; echo "$x $y"
g() { for i in 1 2; do :; done; }
g; echo "i=$i"
