set -- -abc -d val rest; while getopts "abcd:" o; do printf '%s ' "$o"; done; echo "| $OPTIND"
