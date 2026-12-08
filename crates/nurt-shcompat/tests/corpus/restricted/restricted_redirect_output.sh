echo a > out.txt
echo status=$?
echo b >> out.txt
echo status=$?
echo c >| out.txt
echo status=$?
echo d &> out.txt
echo status=$?
echo e <> out.txt
echo status=$?
ls out.txt 2>&1 | head -1
