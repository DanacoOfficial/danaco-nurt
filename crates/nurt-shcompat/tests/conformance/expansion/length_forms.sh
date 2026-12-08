v=hello
a=(x yy zzz)
echo "${#v}" "${#a[@]}" "${#a[1]}" "${#a[*]}"
set -- a bb ccc
echo "${#}" "${#@}" "${#*}" "${#1}" "${#2}"
unset u
echo "${#u}"
