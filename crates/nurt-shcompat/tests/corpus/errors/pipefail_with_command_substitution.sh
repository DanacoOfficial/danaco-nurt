set -o pipefail
v=$(false | true; echo "inside rc=$?")
echo "$v"
x=$(echo hi | false)
echo "rc=$?"
