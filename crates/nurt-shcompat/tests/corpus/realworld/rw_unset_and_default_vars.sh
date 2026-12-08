unset a b; echo "${a-d1} ${a:-d2} ${a=d3} $a ${b+alt} ${b:+alt2}"
c=; echo "${c-d1} ${c:-d2} ${c+alt} ${c:+alt2}"
echo "${a?err}" ; echo "${zz?custom message}" 2>&1; echo "rc=$?"
