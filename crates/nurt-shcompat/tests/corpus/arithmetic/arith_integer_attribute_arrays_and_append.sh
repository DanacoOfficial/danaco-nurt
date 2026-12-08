declare -i arr=1
arr+=2
echo $arr
declare -i a2=(1 2 3)
a2[1]+=5
echo "${a2[@]}"
