declare -A m=([k]=4 [j]=6)
echo $((m[k] * m[j])) $(( m[k] + m[missing] ))
k=j
echo $((m[$k]))
echo $((m[k]++)) ${m[k]}
