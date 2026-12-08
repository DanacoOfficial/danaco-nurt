sleep 5 &
p=$!
kill -TERM $p
wait $p 2>/dev/null
echo "rc=$?"
sleep 5 &
p=$!
kill -KILL $p
{ wait $p; } 2>/dev/null
echo "rc=$?"
