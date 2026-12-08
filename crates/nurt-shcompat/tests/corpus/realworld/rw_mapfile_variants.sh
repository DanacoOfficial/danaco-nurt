printf 'l1\nl2\nl3\n' > lines.txt
mapfile -t lines < lines.txt
echo "${#lines[@]} ${lines[2]}"
mapfile -t -n 2 two < lines.txt; echo "${#two[@]}"
mapfile -t -s 1 skip < lines.txt; echo "${skip[0]}"
mapfile lines2 < lines.txt; printf '[%s]' "${lines2[@]}"; echo
