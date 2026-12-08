x=hello
echo $x ${x} "${x}_suffix" ${x}s
echo ${x:-d} ${y:-d} ${x:+alt} ${y:+alt} ${y-d2}
echo ${#x}
f=path/to/file.tar.gz
echo ${f#*/} ${f##*/} ${f%.*} ${f%%.*}
echo ${y:=assigned} $y
unset y
echo "${y?}" 2>/dev/null; echo "rc=$?"
