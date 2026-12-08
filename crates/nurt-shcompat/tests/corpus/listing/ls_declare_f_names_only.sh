a() { :; }; b() { :; }; c() { :; }
declare -F
declare -F b
declare -F nonexistent; echo "rc=$?"
