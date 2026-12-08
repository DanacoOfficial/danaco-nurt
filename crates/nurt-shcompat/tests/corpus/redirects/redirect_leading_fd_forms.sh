echo a 1>o1.txt
echo b 2>o2.txt >&2
cat o1.txt
cat o2.txt
echo c 1>> o1.txt
cat o1.txt
