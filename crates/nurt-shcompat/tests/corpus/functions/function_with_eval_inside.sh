f() { eval "local v=$1"; echo "$v"; }
f 5
g() { eval 'return 3'; echo no; }
g; echo "rc=$?"
