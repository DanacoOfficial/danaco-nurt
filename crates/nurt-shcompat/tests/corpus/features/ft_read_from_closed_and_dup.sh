exec 5<<<"data"
read -u 5 v; echo "$v"
exec 5<&-
read -u 5 v 2>&1; echo "rc=$?"
echo hi 1>&- 2>/dev/null; echo "rc=$?"
