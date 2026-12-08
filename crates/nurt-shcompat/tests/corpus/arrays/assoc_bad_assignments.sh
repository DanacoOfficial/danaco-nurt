declare -A m
m=(a b) 2>&1
echo "rc=$?"
m=([a]=1 b) 2>&1
echo "rc=$?"
declare -p m
