[[ -n x && ( -z "" || 1 -eq 2 ) ]] && echo yes
[[ ! -e /nonexistent && -d / ]] && echo dir
[[ abc < abd ]] && echo lt
[[ 10 -lt 9 ]] || echo numlt
[[ "a b" == "a b" ]] && echo spaces
[[ foo =~ ^f(o+)$ ]] && echo "${BASH_REMATCH[1]}"
[[ $unset_var == "" ]] && echo unset_empty
[ "a" = "a" -a "b" != "c" ] && echo test_and
[ -f /etc/passwd -o -d /nonexistent ] && echo test_or
