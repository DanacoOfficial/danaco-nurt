gcd() { local a=$1 b=$2; while (( b )); do set -- $b $((a % b)); a=$1; b=$2; done; echo $a; }
lcm() { echo $(( $1 / $(gcd $1 $2) * $2 )); }
gcd 48 18; lcm 4 6
c=27; steps=0; while (( c != 1 )); do (( c % 2 )) && c=$((3*c+1)) || c=$((c/2)); ((steps++)); done; echo "steps=$steps"
