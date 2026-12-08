cat <(echo from_ps)
diff <(echo a) <(echo a) && echo same
diff <(echo a) <(echo b) > /dev/null || echo different
while read -r l; do echo "got $l"; done < <(printf '1\n2\n')
echo done
