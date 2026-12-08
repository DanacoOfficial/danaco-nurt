f(){ echo 1; }; f
g () { echo 2; }; g
function h { echo 3; }; h
function i() { echo 4; }; i
j() { echo 5; } >/dev/null; j; echo "after j"
k() ( echo 6 ); k
l() [[ 1 -eq 1 ]]; l && echo 7
