shopt -s extglob
touch a ab abc b
echo @(a|b)
echo ?(a)b
echo +(a|b)
echo *(a)
echo !(a)
echo a!(b)
echo !(a|b)*
