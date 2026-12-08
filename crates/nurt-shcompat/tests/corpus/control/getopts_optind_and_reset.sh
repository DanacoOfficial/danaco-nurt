set -- -a -b arg
while getopts "ab" o; do echo "o=$o OPTIND=$OPTIND"; done
echo "final OPTIND=$OPTIND"
OPTIND=1
set -- -a
getopts a o; echo "$o $OPTIND"
getopts a o; echo "rc=$? $o $OPTIND"
