exec 2>&1
PS4='TRACE:${LINENO}: '
set -x
echo one
echo two
set +x
