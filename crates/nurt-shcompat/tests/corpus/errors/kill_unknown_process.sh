kill -TERM 99999999
echo "rc=$?"
kill -NOSUCH 1
echo "rc=$?"
