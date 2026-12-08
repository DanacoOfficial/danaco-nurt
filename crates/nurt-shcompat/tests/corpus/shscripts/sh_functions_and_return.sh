f() { echo "f:$1"; return 3; }
f arg; echo "rc=$?"
g() { f "$1"; echo "after"; }
g z
h() { return; }; h; echo $?
fact() { if [ $1 -le 1 ]; then echo 1; else echo $(( $1 * $(fact $(( $1 - 1 ))) )); fi; }
fact 5
