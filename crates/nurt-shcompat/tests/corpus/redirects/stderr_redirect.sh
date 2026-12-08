ls /nonexistent_dir_xyz 2> err.txt
echo "rc=$?"
wc -c < err.txt | tr -d ' ' | grep -c '^[1-9]'
ls /nonexistent_dir_xyz 2>/dev/null
echo ok
