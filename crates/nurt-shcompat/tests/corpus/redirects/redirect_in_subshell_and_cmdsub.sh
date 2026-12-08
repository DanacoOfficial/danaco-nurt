( echo sub > sub.txt )
cat sub.txt
x=$(echo a; echo b >&2) 2>/dev/null
echo "$x"
y=$( { echo in; echo err >&2; } 2>&1 )
echo "$y"
