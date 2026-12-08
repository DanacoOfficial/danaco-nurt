sleep 5 & p=$!
kill $p
wait $p 2>/dev/null; echo "rc=$?"
kill -l 9
kill -l TERM
