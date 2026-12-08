f() {
  local -a l=(1 2 3)
  l[1]=x
  echo "${l[@]}"
}
f
declare -p l 2>&1
readonly -a ro=(1 2)
ro[0]=9
echo "rc=$? ${ro[@]}"
