echo hidden > /dev/null
head -c 4 < /dev/zero | od -An -tx1 | tr -d ' \n'; echo
cat < /dev/null; echo "rc=$?"
