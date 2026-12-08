f() { return 3; }
f; echo $?
g() { return; }
false; g; echo $?
h() { true; return; }
h; echo $?
i() { return 256; }
i; echo $?
j() { return -1; }
j; echo $?
