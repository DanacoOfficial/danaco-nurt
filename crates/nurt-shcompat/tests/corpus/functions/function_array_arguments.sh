f() { local -n ref=$1; ref+=(new); }
a=(1 2)
f a
echo "${a[@]}"
g() { printf '[%s]\n' "$@"; }
g "${a[@]}"
