trap 'echo "exit trap $?"' EXIT
( exit 9 )
echo body
exit 3
