tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; echo cleaned; }
trap cleanup EXIT
touch "$tmp/a"
[ -d "$tmp" ] && echo created
echo body
