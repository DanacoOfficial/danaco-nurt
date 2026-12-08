exec 2>&1
set -x
v=$(echo inner)
( echo sub )
echo "$v"
set +x
