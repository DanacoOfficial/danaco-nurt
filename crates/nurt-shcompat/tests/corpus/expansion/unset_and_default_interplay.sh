x=1
unset x
echo "[${x-unset}]" "[${x:-null}]"
x=
echo "[${x-unset}]" "[${x:-null}]"
unset -v x
x+=abc
echo "$x"
