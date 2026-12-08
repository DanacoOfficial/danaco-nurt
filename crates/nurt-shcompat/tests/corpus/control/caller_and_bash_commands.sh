f() { caller 0; }
f
echo "${BASH_COMMAND-none}"
echo "$BASH_SUBSHELL"
( echo "$BASH_SUBSHELL" )
( ( echo "$BASH_SUBSHELL" ) )
echo "${#BASH_ALIASES[@]} ${#BASH_CMDS[@]}"
