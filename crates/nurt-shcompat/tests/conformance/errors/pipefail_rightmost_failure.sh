set -o pipefail
(exit 3) | (exit 5) | true
echo "rc=$?"
(exit 3) | (exit 5) | (exit 0)
echo "rc=$?"
