declare -i i=3; declare -x x=1; declare -r r=2; declare -a a=(1); declare -A m=([k]=v)
declare -p i x r a m
declare -ix ix=5; declare -p ix
declare -p nonexistent_q 2>&1; echo "rc=$?"
