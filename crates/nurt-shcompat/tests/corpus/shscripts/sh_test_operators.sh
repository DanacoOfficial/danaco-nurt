[ -z "" ] && echo z
[ -n "a" ] && echo n
[ a = a ] && echo eq
[ a != b ] && echo ne
[ 1 -lt 2 ] && [ 2 -ge 2 ] && echo cmp
touch f; [ -f f ] && [ -e f ] && [ ! -d f ] && echo file
[ -d . ] && echo dir
[ -s f ] || echo empty
[ \( 1 -eq 1 \) -a \( 2 -eq 2 \) ] && echo grouped
[ -x /bin/sh ] && echo exec
test 5 -gt 3 && echo test_ok
