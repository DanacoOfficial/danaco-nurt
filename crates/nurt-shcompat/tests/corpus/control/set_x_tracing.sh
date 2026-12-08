set -x
echo traced
x=1
f() { echo in f; }
f
set +x
echo untraced
