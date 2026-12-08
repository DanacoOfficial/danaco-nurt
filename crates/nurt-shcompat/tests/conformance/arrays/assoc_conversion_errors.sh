a=(1 2)
declare -A a 2>&1
echo "rc=$?"
declare -A m
declare -a m 2>&1
echo "rc=$?"
