( exec echo sub_exec; echo no )
echo "main continues"
echo piped | exec cat
echo "after pipe"
