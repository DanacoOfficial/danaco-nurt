set -e
check() { [ "$1" -gt 5 ]; }
if check 3; then echo big; else echo small; fi
check 10 && echo "10 is big"
check 2 || echo "2 is small"
n=0; while check $((n+3)) || [ $n -lt 4 ]; do n=$((n+1)); [ $n -ge 6 ] && break; done; echo "n=$n"
echo done
