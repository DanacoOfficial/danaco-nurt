sleep 0.01 & a=$!; sleep 0.01 & b=$!; [ "$a" != "$b" ] && echo different; wait
