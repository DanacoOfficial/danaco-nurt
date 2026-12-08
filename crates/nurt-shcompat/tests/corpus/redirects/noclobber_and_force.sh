set -C
echo a > nc.txt
echo b > nc.txt 2>/dev/null; echo "rc=$?"
echo c >| nc.txt
cat nc.txt
echo d >> nc.txt
cat nc.txt
set +C
echo e > nc.txt
cat nc.txt
