a=("x y" z)
printf '[%s]\n' "${a[@]}"
printf '[%s]\n' "${a[*]}"
printf '[%s]\n' ${a[@]}
printf '[%s]\n' ${a[*]}
IFS=-
printf '[%s]\n' "${a[*]}"
