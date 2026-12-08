exec 3> three.txt
echo to3 >&3
echo more3 >&3
exec 3>&-
cat three.txt
exec 4< three.txt
read -r line <&4
echo "read: $line"
exec 4<&-
echo hi >&1
echo err >&2 2>/dev/null
