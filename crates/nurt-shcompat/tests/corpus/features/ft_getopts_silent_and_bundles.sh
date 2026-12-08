set -- -ab val -c
while getopts ":ab:c" o; do echo "o=$o OPTARG=[$OPTARG]"; done
set -- -z
OPTIND=1; while getopts ":a" o; do echo "o=$o OPTARG=[$OPTARG]"; done
