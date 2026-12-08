fill() { local -n out=$1; local i; out=(); for i in "${@:2}"; do out+=("$((i*i))"); done; }
fill squares 1 2 3 4; echo "${squares[@]}"
swap() { local -n x=$1 y=$2; local t=$x; x=$y; y=$t; }
a=1 b=2; swap a b; echo "$a $b"
declare -A m=([k]=v); copy() { local -n src=$1 dst=$2; local k; for k in "${!src[@]}"; do dst[$k]=${src[$k]}; done; }; declare -A m2; copy m m2; echo "${m2[k]}"
