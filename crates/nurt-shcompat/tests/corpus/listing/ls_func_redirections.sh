f() { echo a > out; echo b >> out; cat < in; cmd 2>&1; cmd &> all; cmd 3>&-; cmd <<< "here"; cmd >&2; }
declare -f f
