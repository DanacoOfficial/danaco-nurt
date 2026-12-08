out=()
for i in 3 1 2; do ( sleep 0.0$i; echo "job $i" ) > "r$i.txt" & done
wait
cat r1.txt r2.txt r3.txt
