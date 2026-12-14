set -u
echo "${_-x}"
echo "$$" | grep -c '^[0-9]*$'
echo "$?" "$#" "$0" | wc -w | tr -d ' '
