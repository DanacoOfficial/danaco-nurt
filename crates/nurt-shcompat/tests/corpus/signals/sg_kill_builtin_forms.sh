sleep 5 &
p=$!
kill -s TERM $p
wait $p 2>/dev/null; echo "rc=$?"
sleep 5 &
p=$!
kill -TERM -- $p
wait $p 2>/dev/null; echo "rc=$?"
kill -0 $$; echo "rc=$?"
kill -0 999999 2>&1; echo "rc=$?"
kill -l | head -2 | wc -w | tr -d ' '
kill -l 15
kill -l TERM
kill -L 2>&1 | head -1 | wc -w | tr -d ' '
kill 2>&1 | head -1
kill -SIGTERM 2>&1 | head -1
