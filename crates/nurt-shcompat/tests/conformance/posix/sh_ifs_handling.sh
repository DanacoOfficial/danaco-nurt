IFS=:
v='a:b::c'
printf '[%s]\n' $v
IFS=' '
set -- $v
echo $#
IFS=
set -- $v
echo $#
unset IFS
x='  a  b  '
set -- $x
echo $# "$1" "$2"
