sleep 0.05 & 
jobs | sed 's/ *sleep.*/ sleep/' 
jobs -p | grep -c '^[0-9]'
fg 2>&1 | head -1
bg 2>&1 | head -1
wait
disown -a 2>&1; echo "rc=$?"
