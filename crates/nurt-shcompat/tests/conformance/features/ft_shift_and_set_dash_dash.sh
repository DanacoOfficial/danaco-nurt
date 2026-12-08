set -- a b c
shift 0; echo $#
shift 3; echo $#
shift 1 2>&1; echo "rc=$?"
set -- -x; echo "$1"
set -- --; echo "$#"
set a b; echo "$#"
