sleep 0.2 & sleep 0.01 &
jobs | wc -l
wait -n; echo "n=$?"
wait
jobs | wc -l
