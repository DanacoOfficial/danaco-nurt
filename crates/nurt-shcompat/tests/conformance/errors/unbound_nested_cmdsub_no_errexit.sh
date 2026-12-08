set -u
v=$(echo "pre" "$(echo "${nope}")" "post")
echo "after [$v] rc=$?"
