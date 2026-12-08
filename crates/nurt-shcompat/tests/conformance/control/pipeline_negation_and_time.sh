time_out=$( { time true; } 2>&1 | wc -l | tr -d ' ')
echo "$time_out"
TIMEFORMAT='%R'
t=$( { time true; } 2>&1 )
echo "$t" | grep -c '^[0-9]*\.[0-9]*$'
