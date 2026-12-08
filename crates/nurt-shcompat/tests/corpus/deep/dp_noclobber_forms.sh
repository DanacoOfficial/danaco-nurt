set -o noclobber
echo a > f
echo b > f 2>&1; echo "rc=$?"
echo c >| f; cat f
echo d >> f; cat f
echo e <> f; echo "rc=$?"
set +o noclobber
echo g > f; cat f
