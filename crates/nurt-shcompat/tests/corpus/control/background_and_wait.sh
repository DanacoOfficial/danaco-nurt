sleep 0.1 &
pid=$!
wait $pid
echo "rc=$?"
( sleep 0.1; exit 3 ) &
wait $!
echo "rc=$?"
echo bg > bg.txt &
wait
cat bg.txt
