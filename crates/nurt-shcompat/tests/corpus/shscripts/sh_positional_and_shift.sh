set -- a b c d
echo $# "$1" "$4" "${#1}"
shift 2; echo "$@"
set -- ; echo $#
f() { echo "$#:$*"; shift; echo "$#:$*"; }
f x y z
