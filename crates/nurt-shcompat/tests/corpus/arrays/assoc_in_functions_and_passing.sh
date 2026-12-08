f() { local -A l=([x]=1); l[y]=2; echo "${#l[@]}"; }
f
declare -p l 2>&1
declare -A g=([a]=b)
h() { echo "${g[a]}"; g[c]=d; }
h
echo "${g[c]}"
