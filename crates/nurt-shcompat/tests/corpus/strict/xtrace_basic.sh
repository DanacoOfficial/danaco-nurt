set -x
echo hi
x=1
f() { echo in_f; }
f
set +x
echo done
