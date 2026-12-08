trap 'echo got usr1' USR1
kill -USR1 $$
echo after
trap - USR1
trap 'echo bye' EXIT
trap
