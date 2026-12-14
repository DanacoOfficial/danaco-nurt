e=
printf '[%s]\n' $e a $e b "$e" ''
echo $e$e | wc -c | tr -d ' '
