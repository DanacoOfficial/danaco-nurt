set -e
( false; echo "subshell continues" ) || echo "or branch"
echo "after"
