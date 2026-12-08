set -u
echo "${undefined_var-default}"
echo "${undefined_var:-default2}"
echo "${undefined_var+alt}"
echo before
echo "$undefined_var"
echo after
