set -o pipefail
false | true
echo "rc=$?"
true | false | true
echo "rc=$?"
