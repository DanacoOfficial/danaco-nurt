f() { for ((i=0; i<3; i++)); do echo $i; done; select x in a b; do echo $x; break; done; }
declare -f f
