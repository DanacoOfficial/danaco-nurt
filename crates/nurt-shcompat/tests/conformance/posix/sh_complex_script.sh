count() {
  n=0
  for f in "$@"; do
    [ -e "$f" ] && n=$((n+1))
  done
  echo $n
}
touch a b
count a b c
tmp=$(mktemp -d)
[ -d "$tmp" ] && echo made
rmdir "$tmp"
