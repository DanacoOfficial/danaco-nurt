declare -a a
echo "${#a[@]}"
declare -a b=(1 2)
declare -p a b
typeset -a c=(x)
declare -p c
declare -a d=([3]=x)
declare -p d
