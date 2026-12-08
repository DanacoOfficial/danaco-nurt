TIMEFORMAT='%R %U %S'
{ time true; } 2>&1 | wc -w
time -p true 2>&1 | wc -l
TIMEFORMAT='%lR'; { time true; } 2>&1 | grep -c 'm.*s$'
TIMEFORMAT='no_fields'; { time true; } 2>&1
