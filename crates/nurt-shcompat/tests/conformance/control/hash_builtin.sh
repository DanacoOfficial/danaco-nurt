hash -r
hash ls
hash | head -2 | sed 's/^ *[0-9]* *//'
hash -d ls
hash -p /bin/ls myls
hash -t myls
echo "rc=$?"
hash nonexistent_xyz 2>&1; echo "rc=$?"
