v='a b'
a=($v "$v" '$v' "$(echo x y)" $(echo p q))
printf '[%s]\n' "${a[@]}"
echo "${#a[@]}"
