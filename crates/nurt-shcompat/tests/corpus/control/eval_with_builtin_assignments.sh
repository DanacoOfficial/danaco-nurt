eval 'a=1 b=2'
echo "$a $b"
eval "$(printf 'declare -A m=([k]=v)')"
echo "${m[k]}"
name=dyn
eval "$name=value"
echo "$dyn"
eval "arr_$name=(1 2 3)"
echo "${arr_dyn[@]}"
