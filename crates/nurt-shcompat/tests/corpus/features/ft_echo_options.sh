echo -n a; echo b
echo -e 'x\ty'
echo -E 'x\ty'
echo -ne 'a\n'
echo -- -n
echo '-e' 'a'
echo -e '\x41é\0101\c'; echo
shopt -s xpg_echo; echo 'a\tb'
