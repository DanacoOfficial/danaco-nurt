a=1 b=2; echo $a $b
c+=x; c+=y; echo $c
d[2]=x; d[5]=y; echo "${d[@]}"
e=(); e+=(1 2); e+=3; echo "${e[@]}"
f="a b" g=$f; echo "$g"
h=$(echo hi) i=`echo ho`; echo $h $i
j=1 k=$j; echo "[$k]"
l=~; echo "${l:+tilde}"
m=a:~; echo "${m:+tilde}"
