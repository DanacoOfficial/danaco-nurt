sleep 0.05 & p1=$!
sleep 0.01 & p2=$!
wait $p2; echo "p2=$?"
wait $p1; echo "p1=$?"
( exit 7 ) & wait $!; echo "sub=$?"
wait; echo "all=$?"
wait 99999 2>/dev/null; echo "bad=$?"
