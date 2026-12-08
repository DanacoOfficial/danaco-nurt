(sleep 0.05; echo bg) &
echo fg
wait
echo done
sleep 0.01 & p=$!
wait $p; echo $?
(exit 5) & wait $!; echo $?
