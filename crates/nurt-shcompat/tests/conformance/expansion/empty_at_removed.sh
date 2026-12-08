set --
printf '[%s]\n' "$@" "$@" a "$@"
echo "count: $#"
f() { echo $#; }
f "$@" "$@"
f "$@" ""
