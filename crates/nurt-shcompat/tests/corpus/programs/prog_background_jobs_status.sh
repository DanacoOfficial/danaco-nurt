pids=()
for n in 0 3 0 5; do ( exit $n ) & pids+=($!); done
for i in "${!pids[@]}"; do wait "${pids[$i]}"; echo "job $i status $?"; done
