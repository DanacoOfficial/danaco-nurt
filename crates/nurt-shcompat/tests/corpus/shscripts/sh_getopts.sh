set -- -a -b val -c rest1 rest2
while getopts "ab:c" o; do echo "o=$o arg=$OPTARG"; done
shift $((OPTIND - 1)); echo "$@"
OPTIND=1; set -- -x
while getopts "a" o; do echo "o=$o"; done 2>/dev/null
