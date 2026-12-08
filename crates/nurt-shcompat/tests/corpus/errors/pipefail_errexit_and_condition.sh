set -eo pipefail
if false | true; then echo "true branch"; else echo "else branch"; fi
echo "after"
