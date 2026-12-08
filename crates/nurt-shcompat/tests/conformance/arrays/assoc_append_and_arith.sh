declare -A m=([n]=1)
m[n]+=2
echo "${m[n]}"
(( m[n]++ ))
echo "${m[n]}"
m[sum]=$(( m[n] + 1 ))
echo "${m[sum]}"
