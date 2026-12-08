set -- a b c
echo "$# $* $@ $1 ${@:2} ${*: -1}"
echo "${#@} ${#1} ${!#}"
shift 2; echo "$*"
shift; echo "rc=$? $#"
shift; echo "rc=$?" 2>&1
echo "$-" | grep -c 'h'
echo "$0" | sed 's#.*/##'
