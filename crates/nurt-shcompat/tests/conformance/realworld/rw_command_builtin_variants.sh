command -v echo
command -V cd
command -v nonexistent_zzz || echo "rc=$?"
type -t if ls cd
type -P ls | sed 's#.*/##'
f() { :; }
type -t f
