set -- -a -x -b
while getopts "ab:" o; do echo "o=$o OPTARG=[$OPTARG]"; done 2>&1
echo "OPTIND=$OPTIND"
