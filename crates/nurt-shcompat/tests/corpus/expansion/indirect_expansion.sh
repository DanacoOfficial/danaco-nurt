a=target
ptr=a
echo "${!ptr}"
b=(x y z)
ptr2='b[1]'
echo "${!ptr2}"
set -- first second
n=2
echo "${!n}"
echo "${!#}"
