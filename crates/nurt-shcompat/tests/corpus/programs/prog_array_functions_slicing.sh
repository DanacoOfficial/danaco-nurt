a=(zero one two three four five)
echo "${a[@]:2:3}"; echo "${a[@]: -2}"; echo "${#a[@]} ${!a[@]}"
b=("${a[@]:1:2}" x "${a[@]:4}"); echo "${b[*]}"
unset 'a[2]'; echo "${a[*]} | ${!a[*]}"
a=("${a[@]}"); echo "${!a[*]}"
