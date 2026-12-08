export a=(1 2) 2>&1
declare -p a
sh -c 'echo "[$a]"'
