( exit 1 ) & p1=$!
( exit 2 ) & p2=$!
wait $p1; echo "p1=$?"
wait $p2; echo "p2=$?"
wait; echo "all=$?"
wait 99999 2>&1; echo "bad=$?"
