arr=(1 2 3); declare -n e='arr[1]'; echo "$e"; e=9; echo "${arr[@]}"
