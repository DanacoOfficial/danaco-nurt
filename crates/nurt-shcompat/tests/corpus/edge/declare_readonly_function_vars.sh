f() { local -r x=1; x=2; echo "after $?"; }; f 2>&1
