set -C
echo a > c.txt
echo b > c.txt 2>/dev/null; echo "rc=$?"
echo c >| c.txt
cat c.txt
