echo "$#" "$?" "$-" | sed 's/ [a-z]*$//' | cut -c1-6
f() { echo "$0 $#"; }
f a b
echo $$ | grep -c '^[0-9]'
(exit 2); echo $?
sleep 0.01 & echo "$!" | grep -c '^[0-9]'
wait
