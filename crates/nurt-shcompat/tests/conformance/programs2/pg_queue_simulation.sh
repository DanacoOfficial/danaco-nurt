q=(); head=0
enq() { q+=("$1"); }
deq() { echo "${q[head]}"; unset 'q[head]'; head=$((head+1)); }
enq a; enq b; enq c
deq; deq; enq d; deq; deq
echo "left=${#q[@]}"
