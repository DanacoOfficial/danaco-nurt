f() { :; }
g() { :; }
declare -F
declare -F f
declare -F nonexistent; echo "rc=$?"
declare -f nonexistent; echo "rc=$?"
