a=(x y z); i=1
echo "${a[i]} ${a[i+1]} ${a[-1]} ${a[${#a[@]}-1]}"
declare -A m=([k1]=v1); k=k1
echo "${m[$k]} ${m[k1]:-none} ${m[zz]:-none}"
s=abcabc; echo "${s//b/[&]} ${s/b/\&}"
set -- "a b" c; echo "${@/ /_}"
echo "${!a[@]}"
prefix_one=1; prefix_two=2; echo "${!prefix_@}"
