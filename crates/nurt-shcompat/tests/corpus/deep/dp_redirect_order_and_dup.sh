echo a 2>&1 >out.txt | cat; cat out.txt
{ echo err >&2; echo out; } 2>&1 >/dev/null | cat
echo x >&1 >&2 2>/dev/null; echo "rc=$?"
exec 3>&1; echo to3 >&3; exec 3>&-
echo a 1>&2 2>&1 | cat
