trap 'echo "err trap"' ERR
if false; then :; fi
false || true
! false
echo "no trap above"
