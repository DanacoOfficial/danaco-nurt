set -e
n=0
until [ $n -ge 3 ]; do n=$((n+1)); done
echo n=$n
false
echo no
