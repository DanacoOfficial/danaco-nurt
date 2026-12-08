trap 'echo trapped' EXIT
( exit 5 )
echo "after subshell $?"
exit 6
