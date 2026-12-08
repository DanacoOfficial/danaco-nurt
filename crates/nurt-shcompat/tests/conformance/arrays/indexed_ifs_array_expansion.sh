IFS=,
a=(x y z)
echo "${a[*]}"
echo "${a[@]}"
set -- "${a[@]}"
echo "$*"
