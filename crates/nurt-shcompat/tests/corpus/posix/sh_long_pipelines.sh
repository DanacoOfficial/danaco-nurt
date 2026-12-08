seq 1 5 | sed 's/^/n/' | sort -r | head -2
printf 'b\na\nc\n' | sort | tr '\n' ' '; echo
