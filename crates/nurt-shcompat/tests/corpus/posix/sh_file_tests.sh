mkdir d; touch f; ln -s f l; echo x > s
[ -e f ] && echo e
[ -f f ] && echo f
[ -d d ] && echo d
[ -L l ] && echo L
[ -h l ] && echo h
[ -s s ] && echo s
[ -s f ] || echo notS
[ -r f ] && echo r
[ -w f ] && echo w
[ -x f ] || echo notX
chmod +x f
[ -x f ] && echo x
[ f -nt s ] || echo notnt
[ f -ef f ] && echo ef
