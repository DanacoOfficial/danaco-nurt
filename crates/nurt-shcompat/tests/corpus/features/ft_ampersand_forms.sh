echo a & wait
{ echo b; } & wait
( echo c ) & wait
echo d && echo e & wait
true & false & wait; echo "rc=$?"
