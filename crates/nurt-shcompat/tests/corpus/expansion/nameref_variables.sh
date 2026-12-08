v=target
declare -n r=v
echo "$r"
r=changed
echo "$v"
echo "${!r}"
unset r
echo "[$r] $v"
