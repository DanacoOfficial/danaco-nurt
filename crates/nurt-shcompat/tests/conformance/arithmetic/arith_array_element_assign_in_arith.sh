(( arr[2] = 7 ))
echo "${arr[@]} ${!arr[@]}"
(( arr[arr[2]-5] = 1 ))
echo "${arr[@]}"
