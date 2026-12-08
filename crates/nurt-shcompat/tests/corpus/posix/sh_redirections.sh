echo out > f.txt
cat f.txt
echo more >> f.txt
cat < f.txt
ls /nonexistent_xyz 2> /dev/null
echo "rc=$?"
echo err >&2 2>/dev/null
exec 3> g.txt
echo three >&3
exec 3>&-
cat g.txt
{ echo a; echo b; } > h.txt
cat h.txt
