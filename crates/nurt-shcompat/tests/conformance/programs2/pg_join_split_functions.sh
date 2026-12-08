join() { local IFS=$1; shift; printf '%s' "$*"; }
join , a b c; echo
join ' | ' x y; echo
split() { local IFS=$1; read -ra parts <<< "$2"; printf '[%s]' "${parts[@]}"; echo; }
split : "a:b::c"
split ' ' "  lead trail  "
