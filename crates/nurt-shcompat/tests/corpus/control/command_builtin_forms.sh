command echo hi
command -v echo
command -v nonexistent_xyz; echo "rc=$?"
command -V echo
f() { :; }
command -v f
command -V f
alias ll=ls 2>/dev/null
command -p echo p
