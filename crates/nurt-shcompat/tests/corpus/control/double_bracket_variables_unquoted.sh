v='a b'
[[ $v == 'a b' ]] && echo nosplit
[[ $v == a* ]] && echo glob_ok
e=
[[ -z $e ]] && echo empty_ok
[[ $e == "" ]] && echo eq_empty
unset u
[[ -z $u ]] && echo unset_ok
[[ -v u ]] || echo not_set
v2=1
[[ -v v2 ]] && echo is_set
