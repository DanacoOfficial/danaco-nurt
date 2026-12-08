sleep 5 &
p=$!
kill $p
wait $p 2>/dev/null
echo "rc=$?"
sleep 5 & p=$!
kill -9 $p
wait $p 2>/dev/null
echo "rc=$?"
kill -0 $$ && echo alive
kill -l | head -c 20 | tr '\n' ' '; echo
kill -l 9 15
