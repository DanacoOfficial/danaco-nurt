a=(a 'b c' d)
echo "${a[@]@Q}"
printf '[%s]\n' "${a[@]@U}"
echo "${a[@]@K}"
declare -A m=([x]=1 [y]=2)
echo "${m[@]@K}" | tr ' ' '\n' | sort | tr '\n' ' '; echo
