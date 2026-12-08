set -- a b
shift x
echo "x $?"
shift 3
echo "3 $?"
shift -1
echo "-1 $?"
shift 1 2
echo "1 2 $?"
