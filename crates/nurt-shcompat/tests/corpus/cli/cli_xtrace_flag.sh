x=1
echo "$x" "a b"
f() { echo in_f; }
f
for i in 1 2; do :; done
[[ $x == 1 ]] && echo yes
(( x + 1 ))
