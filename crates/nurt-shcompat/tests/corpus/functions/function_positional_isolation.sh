set -- main1 main2
f() { echo "in f: $1 $#"; set -- changed; echo "changed: $1"; }
f arg1
echo "after: $1 $#"
g() { shift; echo "$@"; }
g a b c
echo "$@"
