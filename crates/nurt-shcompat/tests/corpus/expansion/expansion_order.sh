x='$y' y=Y
echo $x "$x"
eval echo $x
a='b c'
printf '[%s]\n' ${a} "${a}" ${a:+$a} "${a:+$a}"
