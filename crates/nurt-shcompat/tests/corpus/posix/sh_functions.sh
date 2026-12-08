f() { echo "args: $# $1 $2"; return 3; }
f a b
echo "rc=$?"
g() { local x=inner; echo $x; }
x=outer
g
echo $x
h() { echo "$@"; }
h 1 "2 3" 4
fact() { if [ $1 -le 1 ]; then echo 1; else echo $(( $1 * $(fact $(($1-1))) )); fi; }
fact 5
