exec 10> ten.txt
echo ten >&10
exec 10>&-
cat ten.txt
exec 11< ten.txt
read -r z <&11
echo "$z"
exec 11<&-
