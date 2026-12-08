set -- "a b" c d
IFS=:
echo "$*"; echo "$@"; echo $*
printf '[%s]' "$*"; echo
printf '[%s]' $*; echo
IFS=
echo "$*"; printf '[%s]' $*; echo
unset IFS
a=(x "y z"); echo "${a[*]}"; printf '[%s]' "${a[@]}"; echo
IFS=,; echo "${a[*]}"
