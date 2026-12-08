cat < /nonexistent_file 2>&1
echo "rc=$?"
echo x > /nonexistent_dir/f 2>&1
echo "rc=$?"
{ echo a; } > /nonexistent_dir/f 2>&1
echo "rc=$?"
echo still
