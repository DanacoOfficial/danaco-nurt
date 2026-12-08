a=([2]=x [5]=y)
echo "${!a[@]} ${#a[@]}"
a+=([7]=z w)
declare -p a
unset 'a[5]'; echo "${a[@]}"
a=(); echo "${#a[@]}"
b=(1 2 3); unset 'b[@]'; echo "${#b[@]}"
c=(1 2 3); c[5]=6; echo "${!c[@]}"
