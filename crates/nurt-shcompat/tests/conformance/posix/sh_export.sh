export A=1
B=2
export B
sh -c 'echo "$A $B"'
export -p | grep -c '^export [AB]='
unset A
sh -c 'echo "[$A]"'
