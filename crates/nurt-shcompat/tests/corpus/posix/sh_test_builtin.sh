[ -n "x" ] && echo n
[ -z "" ] && echo z
[ a = a ] && echo eq
[ a != b ] && echo ne
[ 1 -lt 2 ] && echo lt
[ -f /etc/passwd ] && echo file
[ -d /tmp ] && echo dir
[ ! -e /nonexistent_xyz ] && echo notexist
[ 1 -eq 1 -a 2 -eq 2 ] && echo and
[ 1 -eq 2 -o 2 -eq 2 ] && echo or
test 5 -gt 3 && echo gt
[ "" ] || echo empty_false
