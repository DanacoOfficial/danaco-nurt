( sleep 0.1; exit 4 ) &
( sleep 0.3; exit 5 ) &
wait -n; echo "first=$?"
wait -n; echo "second=$?"
wait -n 2>&1; echo "none=$?"
