echo "$SHLVL"
( echo "$SHLVL" )
echo $((BASHPID == $$))
( echo $((BASHPID != $$)) )
echo $PPID | grep -c '^[0-9]*$'
