trap 'echo "err trap at line $LINENO status $?"' ERR
false
echo "continues"
(exit 3)
echo "continues again"
