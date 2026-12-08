x=global
f() { x=changed_in_f; g; }
g() { echo "g sees $x"; }
f
echo "$x"
h() { local y=1; i; echo "h y=$y"; }
i() { y=2; }
h
