sleep 0.05 &
echo "[$!]" | grep -c '^\[[0-9][0-9]*\]$'
wait
echo "$$" | grep -c '^[0-9][0-9]*$'
echo "$BASHPID" | grep -c '^[0-9][0-9]*$'
( echo "$$ $BASHPID" | awk '{print ($1 != $2)}' )
