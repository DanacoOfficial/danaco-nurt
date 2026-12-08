split() { local IFS=$1 s=$2; read -ra parts <<< "$s"; printf '[%s]' "${parts[@]}"; echo; }
split : "a:b::c"; split , "x,y"; split ' ' "  lead  trail  "
IFS=, read -r a b c <<< "1,2,3,4,5"; echo "$a|$b|$c"
