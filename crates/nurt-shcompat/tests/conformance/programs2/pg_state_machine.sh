state=start; input="a b a c"
for tok in $input; do
  case $state:$tok in
    start:a) state=got_a;;
    got_a:b) state=got_ab;;
    got_ab:a) state=got_aba;;
    *) state=start;;
  esac
  echo "$tok -> $state"
done
