echo a > f1; echo b >> f1; cat f1
cat < f1 > f2; cat f2
echo err 2>&1 >/dev/null | cat
echo out >&2 2>/dev/null; echo "rc=$?"
ls nonexistent_zzz 2>/dev/null; echo "rc=$?"
echo both &> both.txt; cat both.txt
echo more &>> both.txt; wc -l < both.txt | tr -d ' '
exec 5<>rw.txt; echo rw >&5; exec 5>&-; cat rw.txt
