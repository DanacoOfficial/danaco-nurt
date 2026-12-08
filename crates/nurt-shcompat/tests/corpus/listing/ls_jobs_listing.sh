sleep 5 & sleep 6 &
jobs
jobs -l | sed 's/ [0-9][0-9]* / PID /'
jobs -p | wc -l
jobs -r | wc -l
jobs -s | wc -l
kill %1 %2
wait 2>/dev/null
