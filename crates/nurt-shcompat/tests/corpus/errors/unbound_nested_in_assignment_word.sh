set -eu
x=a$(echo "${nope}")b
echo "after $x"
