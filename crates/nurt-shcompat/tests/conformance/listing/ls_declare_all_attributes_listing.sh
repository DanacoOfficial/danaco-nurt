declare -i i=1; declare -a a=(1); declare -A A=([k]=v); declare -r r=1; declare -x x=1; declare -l l=A; declare -u u=a; declare -n n=r
declare -p i a A r x l u n
declare -px | grep -c ' x='
