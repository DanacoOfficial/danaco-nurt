f1() { if a; then b; elif c; then d; else e; fi; }
f2() { case $x in a|b) echo ab;; c) echo c;& d) echo d;;& *) :;; esac; }
f3() { while a | b; do c; done; until d; do e; done; }
f4() { for ((i=0;i<3;i++)); do echo $i; done; select s in a b; do echo $s; done; }
f5() { [[ -n $x && $y == z ]] && echo yes; (( x++ )); (( y = 2 )); }
f6() { a && b || c; d & e; ! f; time g; }
for n in f1 f2 f3 f4 f5 f6; do declare -f $n; echo "-----"; done
