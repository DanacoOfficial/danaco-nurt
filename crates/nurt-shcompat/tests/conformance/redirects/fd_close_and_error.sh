echo test >&9
echo "rc=$?"
exec 5>&-
echo "closed 5 ok"
exec 6<&-
