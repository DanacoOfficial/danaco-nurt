f() { echo imported; }
export -f f
/usr/bin/env | grep -c '^BASH_FUNC_f%%='
bash -c 'f' 2>&1
