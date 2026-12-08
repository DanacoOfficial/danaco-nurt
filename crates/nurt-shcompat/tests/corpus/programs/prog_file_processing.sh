mkdir data; cd data
for i in 3 1 2; do printf 'line %d\nline %d b\n' $i $i > "f$i.txt"; done
for f in f*.txt; do printf '%s: %d lines, %d words\n' "$f" "$(wc -l < "$f")" "$(wc -w < "$f")"; done
cat f*.txt | sort | uniq -c | sed 's/^ *//' | head -3
ls | sort -r | tr '\n' ' '; echo
total=0; for f in *; do n=$(wc -c < "$f"); total=$((total + n)); done; echo "total bytes: $total"
