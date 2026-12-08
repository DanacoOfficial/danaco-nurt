TIMEFORMAT='%R'
time true 2>/dev/null
{ time true; } 2>&1 | grep -c '^[0-9.]*$'
TIMEFORMAT='r=%0R'; { time sleep 0; } 2>&1 | cut -c1-3
