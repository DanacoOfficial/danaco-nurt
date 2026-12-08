exec 3>out1.txt 4>out2.txt
for i in 1 2 3; do echo "line $i" >&3; (( i % 2 )) && echo "odd $i" >&4; done
exec 3>&- 4>&-
cat out1.txt; echo ---; cat out2.txt
exec 5<out1.txt
while read -r -u 5 l; do echo "read: $l"; done
exec 5<&-
