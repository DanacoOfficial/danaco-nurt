s=scalar
echo "${s[0]}" "${s[1]}" "${#s[@]}"
s[1]=x
declare -p s
a=(x y)
echo "$a" "${a}" "$a[1]"
a=z
declare -p a
