x=$(echo a b c)
echo "$x"
set -- $x
echo $#
