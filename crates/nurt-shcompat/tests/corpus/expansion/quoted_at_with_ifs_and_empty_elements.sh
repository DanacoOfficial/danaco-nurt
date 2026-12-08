set -- a '' b
printf '[%s]\n' "$@"
printf '[%s]\n' $@
IFS=:
printf '[%s]\n' "$*"
