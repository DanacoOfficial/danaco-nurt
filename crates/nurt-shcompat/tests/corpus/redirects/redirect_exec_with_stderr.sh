exec 2> e.txt
ls /nonexistent_xyz
exec 2>&1
cat e.txt | grep -c nonexistent
