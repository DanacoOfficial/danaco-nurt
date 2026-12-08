echo 'a b  c' | { read -a w; declare -p w; }
echo 'a:b:c' | { IFS=: read -a w; declare -p w; }
echo '' | { read -a w; declare -p w; }
