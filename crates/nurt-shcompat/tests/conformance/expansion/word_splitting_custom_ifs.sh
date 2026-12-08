IFS=:
v='a:b::c:'
printf '[%s]\n' $v
v=':a'
printf '[%s]\n' $v
IFS=': '
v='a : b'
printf '[%s]\n' $v
v='a  :  :b'
printf '[%s]\n' $v
