a=(file1.txt file2.log)
echo "${a[0]%.txt}" "${a[1]/log/LOG}" "${a[@]^^}"
