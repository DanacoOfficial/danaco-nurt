echo "$(echo a; echo b)"
echo `echo back`
x=$(printf 'a\n\n'); echo "[$x]"
echo "$(echo "nested $(echo deep)")"
y=$(exit 3); echo $?
echo $(( $(echo 4) + 1 ))
