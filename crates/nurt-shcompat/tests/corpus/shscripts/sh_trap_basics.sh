trap 'echo bye' EXIT
trap 'echo int' INT
kill -INT $$
echo after
trap - INT
trap
