l="a b c"
for i in $l; do l="x y"; echo $i; done
a=(1 2 3)
for i in "${a[@]}"; do a+=(9); echo $i; done
echo "${#a[@]}"
