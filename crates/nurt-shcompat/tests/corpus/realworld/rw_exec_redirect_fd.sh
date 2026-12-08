exec 3>out.txt
echo to_fd3 >&3
exec 3>&-
cat out.txt
exec 4<out.txt
read -r line <&4
echo "read: $line"
exec 4<&-
