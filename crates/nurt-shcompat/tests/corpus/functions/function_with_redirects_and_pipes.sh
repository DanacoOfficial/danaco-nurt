f() { echo out; echo err >&2; } 
f 2>/dev/null
f > o.txt 2>&1
sort o.txt
f 2>&1 | sort
