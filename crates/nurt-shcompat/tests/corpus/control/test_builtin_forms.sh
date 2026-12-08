test 1 -eq 1 && echo t1
[ "a" = "a" ] && echo t2
[ ! -e /nonexistent_xyz ] && echo t3
[ -n "" ] || echo t4
[ -z "" ] && echo t5
[ 1 -lt 2 -a 2 -lt 3 ] && echo t6
[ 1 -gt 2 -o 2 -lt 3 ] && echo t7
[ \( 1 -eq 1 \) ] && echo t8
test -z && echo t9
[ a = a ] && echo t10
[ -n ] && echo t11
