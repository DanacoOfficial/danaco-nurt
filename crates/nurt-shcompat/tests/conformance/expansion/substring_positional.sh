set -- a b c d e
printf '[%s]\n' "${@:2}" 
printf '[%s]\n' "${@:2:2}"
printf '[%s]\n' "${@: -2}"
printf '[%s]\n' "${*:3}"
printf '[%s]\n' "${@:0:2}"
