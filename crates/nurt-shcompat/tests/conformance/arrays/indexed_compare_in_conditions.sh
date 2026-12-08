a=(x y)
[[ ${a[1]} == y ]] && echo yes
[ "${#a[@]}" -eq 2 ] && echo two
[[ -v a[1] ]] && echo set1
[[ -v a[5] ]] || echo unset5
