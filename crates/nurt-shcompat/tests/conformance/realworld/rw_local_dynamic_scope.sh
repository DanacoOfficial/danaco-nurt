x=global
show() { echo "x=$x"; }
f() { local x=local; show; }
f; show
g() { x=changed; }
g; echo "$x"
h() { local -; set -f; echo *; }
touch zz; h; echo zz*
