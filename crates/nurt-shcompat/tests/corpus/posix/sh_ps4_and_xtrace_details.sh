exec 2>&1
PS4='+ '
set -x
f() { echo in; }
f
set +x
