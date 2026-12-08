f() { return 5; echo no; }
f; echo $?
g() { false; }
g; echo $?
h() { true; false; true; }
h; echo $?
return 3 2>&1; echo "rc=$?"
