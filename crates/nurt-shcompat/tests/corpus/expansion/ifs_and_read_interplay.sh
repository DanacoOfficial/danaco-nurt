IFS=,
set -- a,b c,d
echo "$*"
echo "$@"
IFS=' '
