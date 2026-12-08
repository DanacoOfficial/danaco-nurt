set -o errexit -o nounset
echo "$-" | grep -o '[eu]' | sort | tr -d '\n'; echo
