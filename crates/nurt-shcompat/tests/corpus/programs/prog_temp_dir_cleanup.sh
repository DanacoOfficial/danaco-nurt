set -eu
work=$(mktemp -d "$PWD/work.XXXXXX")
cleanup() { rm -rf "$work"; echo "cleaned"; }
trap cleanup EXIT
echo data > "$work/file"
[ -f "$work/file" ] && echo "created $(basename "$work/file")"
ls "$work" | wc -l | tr -d ' '
