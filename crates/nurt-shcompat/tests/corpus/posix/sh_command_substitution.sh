echo $(echo hi) `echo there`
x=$(printf 'a\nb\n')
echo "$x"
echo "$(echo "nested $(echo deep)")"
echo `echo \`echo inner\``
v=$(exit 3); echo "rc=$?"
