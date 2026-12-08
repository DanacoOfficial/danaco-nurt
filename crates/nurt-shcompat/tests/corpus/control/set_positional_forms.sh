set -- a b c
echo "$# $@"
set --
echo "$#"
set -- -x 2>/dev/null; echo "$-" | grep -c x
set +x
set -- -- a
echo "$# $1"
set a b
echo "$# $1"
