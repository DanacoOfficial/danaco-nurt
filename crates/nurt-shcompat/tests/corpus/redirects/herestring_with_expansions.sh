a=(1 2 3)
cat <<< "${a[@]}"
cat <<< "$((1+1))"
cat <<< ${a[*]}
read -r p q <<< "one two"
echo "$q $p"
