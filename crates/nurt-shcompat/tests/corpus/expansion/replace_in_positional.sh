set -- foo bar
printf '[%s]\n' "${@/o/0}" "${*//a/A}"
