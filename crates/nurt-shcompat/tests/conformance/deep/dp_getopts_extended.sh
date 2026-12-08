OPTERR=0
set -- -x -a
while getopts "a" o; do echo "o=$o"; done
OPTIND=1
set -- -a -- -b
while getopts "ab" o; do echo "o=$o"; done; echo "OPTIND=$OPTIND"
OPTIND=1; set -- -ab
getopts "ab" o; echo "$o $OPTIND"; getopts "ab" o; echo "$o $OPTIND"
f() { OPTIND=1; local o; while getopts "x:" o; do echo "f:$o:$OPTARG"; done; }
f -x val
