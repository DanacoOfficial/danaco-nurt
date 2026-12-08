a=(a b c d e)
unset 'a[1]' 'a[3]'
echo "${!a[@]}"
a+=(f)
echo "${!a[@]}"
a=("${a[@]}")
echo "${!a[@]}"
