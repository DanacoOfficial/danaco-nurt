a=()
for i in 1 2 3; do a+=("item $i"); done
printf '[%s]\n' "${a[@]}"
a=("${a[@]:1}")
echo "${#a[@]}"
