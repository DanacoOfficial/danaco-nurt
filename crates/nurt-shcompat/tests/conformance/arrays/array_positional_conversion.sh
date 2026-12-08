set -- p q r
a=("$@")
echo "${#a[@]}"
set -- "${a[@]:1}"
echo "$@"
b=($@)
echo "${#b[@]}"
