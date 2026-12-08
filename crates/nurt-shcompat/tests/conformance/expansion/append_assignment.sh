s=a
s+=b
echo "$s"
n=1
declare -i n
n+=2
echo "$n"
a=(1 2)
a+=(3 4)
a+=5
echo "${a[@]}" "${#a[@]}"
