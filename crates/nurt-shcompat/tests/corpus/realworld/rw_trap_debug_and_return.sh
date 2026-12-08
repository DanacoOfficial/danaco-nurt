trap 'echo DEBUG: $BASH_COMMAND' DEBUG
a=1
f() { echo in_f; }
f
trap - DEBUG
