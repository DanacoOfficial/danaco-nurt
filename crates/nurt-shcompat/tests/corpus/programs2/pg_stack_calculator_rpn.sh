rpn() {
  local -a st=(); local t
  for t; do
    case $t in
      +) st=("${st[@]:0:${#st[@]}-2}" $(( st[-2] + st[-1] )));;
      -) st=("${st[@]:0:${#st[@]}-2}" $(( st[-2] - st[-1] )));;
      '*') st=("${st[@]:0:${#st[@]}-2}" $(( st[-2] * st[-1] )));;
      /) st=("${st[@]:0:${#st[@]}-2}" $(( st[-2] / st[-1] )));;
      *) st+=("$t");;
    esac
  done
  echo "${st[0]}"
}
rpn 3 4 + 2 '*'
rpn 10 2 8 '*' + 3 -
