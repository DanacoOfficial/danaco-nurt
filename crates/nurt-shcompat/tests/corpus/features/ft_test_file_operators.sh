touch f; mkdir d; ln -s f l; mkfifo p 2>/dev/null
[ -e f ] && [ -f f ] && [ -r f ] && [ -w f ] && echo basic
[ -d d ] && [ -L l ] && [ -h l ] && echo dir_link
[ -s f ] || echo empty
echo x > f; [ -s f ] && echo nonempty
[ f -nt d ] || echo not_newer
[ f -ef l ] && echo same
[ -p p ] && echo fifo
[ -t 0 ] || echo not_tty
[ -O f ] && echo owned
chmod 000 f; [ -r f ] ; echo "r=$?"
