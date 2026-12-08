printf 'line1\nline2\n' > f.txt
echo "$(<f.txt)"
v=$(<f.txt)
echo "[$v]"
echo $(<nonexistent_file.txt) end
