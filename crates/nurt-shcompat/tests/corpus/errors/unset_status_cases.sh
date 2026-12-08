unset 1x 2>/dev/null
echo "1x $?"
unset -v 1x 2>/dev/null
echo "-v 1x $?"
unset -f 1x 2>/dev/null
echo "-f 1x $?"
unset nonexistent
echo "nonexistent $?"
