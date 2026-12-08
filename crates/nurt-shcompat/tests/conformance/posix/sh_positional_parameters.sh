set -- a b c
echo $# $1 $2 $3 "$*" "$@"
shift
echo $# $1
set -- "x y" z
for i in "$@"; do echo "[$i]"; done
for i in "$*"; do echo "[$i]"; done
IFS=,
echo "$*"
unset IFS
echo "$*"
set --
echo $#
