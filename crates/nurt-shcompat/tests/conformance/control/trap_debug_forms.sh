trap 'echo "DEBUG $BASH_COMMAND"' DEBUG
echo one
x=1
trap - DEBUG
echo two
