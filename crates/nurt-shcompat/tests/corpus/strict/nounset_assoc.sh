set -u
declare -A m=([a]=1)
echo "${m[a]}"
echo "${m[b]-nokey}"
echo "${m[b]}"
