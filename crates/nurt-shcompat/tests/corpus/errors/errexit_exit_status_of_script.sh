set -e
echo "before"
exit_code() { return 3; }
exit_code
echo "not reached"
