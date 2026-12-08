hash -r
hash ls 2>&1; echo "rc=$?"
hash -t ls | sed 's#.*/##'
hash nonexistent_zz 2>&1; echo "rc=$?"
hash -d ls; hash -t ls 2>&1; echo "rc=$?"
hash -p /bin/echo myecho; hash -t myecho
