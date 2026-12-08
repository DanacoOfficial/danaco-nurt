set -o posix
readonly rv=1
rv=2 2>/dev/null
echo "not reached in posix mode"
