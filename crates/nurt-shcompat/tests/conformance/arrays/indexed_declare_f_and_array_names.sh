a=(1) b=(2)
declare -a | grep -c '^declare -a [ab]='
echo ${!a[@]} ${!b[@]}
