set -- a -b; while getopts "b" o; do echo $o; done; echo "OPTIND=$OPTIND"
