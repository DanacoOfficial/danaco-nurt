sleep 5 & sleep 6 &
jobs
jobs -l | sed 's/ [0-9][0-9]* / PID /'
jobs -p | wc -l | tr -d ' '
jobs -r | wc -l | tr -d ' '
jobs -s | wc -l | tr -d ' '
kill %1 %2
wait 2>/dev/null
