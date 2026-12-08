echo one | tee t1.txt > /dev/null
echo two | tee -a t1.txt > /dev/null
cat t1.txt
