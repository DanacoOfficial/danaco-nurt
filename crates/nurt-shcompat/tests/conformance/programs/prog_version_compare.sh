vercmp() {
  local IFS=. a=($1) b=($2) i
  for ((i=0; i<${#a[@]} || i<${#b[@]}; i++)); do
    (( ${a[i]:-0} > ${b[i]:-0} )) && { echo ">"; return; }
    (( ${a[i]:-0} < ${b[i]:-0} )) && { echo "<"; return; }
  done
  echo "="
}
vercmp 1.2.3 1.2.4; vercmp 2.0 1.9.9; vercmp 1.0 1.0.0; vercmp 10.1 9.99
