export A=1 B
B=2
sh -c 'echo "$A $B"'
unset A
sh -c 'echo "[$A] $B"'
export -n B
sh -c 'echo "[$B]"'
