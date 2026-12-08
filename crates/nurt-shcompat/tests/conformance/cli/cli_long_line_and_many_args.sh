set -- $(seq 1 2000)
echo $#
echo "${@: -1}"
