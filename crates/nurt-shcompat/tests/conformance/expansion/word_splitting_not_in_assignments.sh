v='a   b'
x=$v
echo "[$x]"
y=$v$v
echo "[$y]"
case $v in 'a   b') echo matched;; esac
[[ $v == 'a   b' ]] && echo dbl
