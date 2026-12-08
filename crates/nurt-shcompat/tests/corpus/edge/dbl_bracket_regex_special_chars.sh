[[ 'a.b' =~ ^a\.b$ ]] && echo 1; [[ 'a b' =~ ^a[[:space:]]b$ ]] && echo 2; [[ ab =~ ^(a|b)+$ ]] && echo 3
