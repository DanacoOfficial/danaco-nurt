echo "$0" | sed 's#.*/##'
echo "$# $1 $3"
shift 2
echo "$#"
set -- x
echo "$@"
