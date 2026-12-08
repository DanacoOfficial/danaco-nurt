f() {
  local -i n=5
  n+=2
  local -a arr=(1 2)
  local -A map=([k]=v)
  local -r ro=1
  local -x ex=exported
  echo "$n ${arr[1]} ${map[k]} $ro"
  sh -c 'echo "env: $ex"'
  local -l lower=ABC
  local -u upper=abc
  echo "$lower $upper"
}
f
