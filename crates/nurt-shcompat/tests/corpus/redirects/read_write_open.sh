echo initial > rw.txt
exec 3<> rw.txt
read -r a <&3
echo "$a"
echo appended >&3
exec 3>&-
cat rw.txt
