TIMEFORMAT='%R'; { time true; } 2>&1 | grep -c '^[0-9]*\.[0-9]*$'
TIMEFORMAT='r=%0R u=%0U'; { time true; } 2>&1 | grep -c '^r=0 u=0$'
