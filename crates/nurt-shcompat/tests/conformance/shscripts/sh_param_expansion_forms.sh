v=hello.world.txt
echo "${v%.*} ${v%%.*} ${v#*.} ${v##*.} ${#v}"
unset u; echo "${u-d} ${u:-d} ${u+a} ${u:+a} ${u=assigned} $u"
e=; echo "${e-d} ${e:-d} ${e+a} ${e:+a}"
