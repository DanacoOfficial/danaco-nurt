set -- a b c
printf '[%s]\n' "x$@y" "[$@]" "$@$@" "-$@-"
set --
printf '[%s]\n' "x$@y" "$@" "[$@]"
