declare -n ref=target
target=9
echo $((ref + 1))
(( ref = 20 ))
echo $target
