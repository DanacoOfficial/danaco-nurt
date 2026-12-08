sleep 0.02 & a=$!
sleep 0.01 & b=$!
wait $a $b; echo "rc=$?"
( exit 3 ) & wait $!; echo "rc=$?"
wait -n 2>&1; echo "rc=$?"
sleep 0.01 & wait -n; echo "rc=$?"
