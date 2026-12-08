f() { echo "in f: $1"; }
declare -f f
declare -F f
export -f f
env | grep -c '^BASH_FUNC_f%%='
