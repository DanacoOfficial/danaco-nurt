tobin() { local n=$1 r=; (( n == 0 )) && r=0; while (( n > 0 )); do r=$((n%2))$r; n=$((n/2)); done; echo $r; }
tobin 10; tobin 255; tobin 0
printf '%d %o %x %X\n' 255 255 255 255
echo $((2#1010)) $((8#17)) $((16#ff))
printf '%b\n' '\x41\x42'
