pad() { printf '%-*s|%*s|\n' "$1" "$2" "$1" "$3"; }
pad 8 left right; pad 3 toolong x
repeat() { local s= i; for ((i=0;i<$2;i++)); do s+=$1; done; printf '%s' "$s"; }
echo "$(repeat '=-' 5)"; printf '%s\n' "$(repeat x 0)end"
