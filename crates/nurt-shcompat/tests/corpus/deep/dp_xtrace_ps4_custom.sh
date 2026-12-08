PS4='[$LINENO]> '
set -x
echo a
f() { echo in; }
f
set +x
PS4='+ '
set -x
: "$((1+2))"
