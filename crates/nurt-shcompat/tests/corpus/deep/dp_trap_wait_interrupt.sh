trap 'echo got_usr1' USR1
sleep 0.3 &
pid=$!
( sleep 0.05; kill -USR1 $$ ) &
wait $pid; echo "rc=$?"
wait
