v='a b c'
IFS=
printf '[%s]\n' $v
unset IFS
printf '[%s]\n' $v
IFS=x
v=axbxc
printf '[%s]\n' $v ${v//x/ }
