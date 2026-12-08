for v in 42 -7 3.14 abc "" "12 3" 0x1f; do
  if [[ $v =~ ^-?[0-9]+$ ]]; then echo "'$v' int"
  elif [[ $v =~ ^-?[0-9]+\.[0-9]+$ ]]; then echo "'$v' float"
  elif [[ -z $v ]]; then echo "'$v' empty"
  else echo "'$v' other"; fi
done
