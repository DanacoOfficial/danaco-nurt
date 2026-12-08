diff <(printf '1\n2\n3\n') <(printf '1\n3\n4\n')
echo "rc=$?"
while read -r l; do echo "got $l"; done < <(printf 'x\ny\n')
printf '%s\n' z y x | tee >(sort > sorted.txt) > /dev/null
# The writer of the substitution belongs to the pipeline element, so it is
# awaited by polling for its output.
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30; do [ -s sorted.txt ] && break; sleep 0.1; done
cat sorted.txt
