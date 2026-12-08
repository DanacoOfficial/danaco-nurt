command -v echo
command -v nonexistent_xyz; echo "rc=$?"
f() { :; }
command -v f
type echo | sed 's/ is .*/ is X/'
