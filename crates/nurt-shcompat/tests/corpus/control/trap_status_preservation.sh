trap 'echo "in trap: $?"; false' USR1
true
kill -USR1 $$
echo "after trap: $?"
false
kill -USR1 $$
echo "after trap2: $?"
