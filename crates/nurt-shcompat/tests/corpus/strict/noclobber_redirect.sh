set -C
echo a > f.txt
echo b > f.txt; echo "rc=$?"
echo c >| f.txt
cat f.txt
echo d >> f.txt
cat f.txt
