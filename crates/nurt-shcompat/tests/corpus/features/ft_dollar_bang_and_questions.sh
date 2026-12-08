echo $! "[${!-unset}]"
sleep 0.01 & echo $! | grep -c '^[0-9]*$'
wait; true; echo $?
false; echo $?; echo $?
