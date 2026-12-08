a=(x y)
a[0]+=z
echo "${a[@]}"
b=plain
b+=(extra)
declare -p b
