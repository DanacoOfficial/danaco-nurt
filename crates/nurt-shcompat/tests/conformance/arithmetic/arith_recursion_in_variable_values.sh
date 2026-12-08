a=b b=a
echo $((a)) 2>&1
echo "rc=$?"
x='x+1'
echo $((x)) 2>&1
echo "rc=$?"
