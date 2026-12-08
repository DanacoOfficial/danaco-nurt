f() { ( return 4 ); echo "after subshell $?"; }
f
g() { echo x | { read -r v; return 9; }; echo "pipe rc $?"; }
g
