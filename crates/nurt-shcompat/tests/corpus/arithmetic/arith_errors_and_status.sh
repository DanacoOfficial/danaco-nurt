echo $((1/0)) 2>&1
echo "rc=$?"
echo $((5%0)) 2>&1
echo "rc=$?"
echo $((1 +)) 2>&1
echo "rc=$?"
echo $((1 2)) 2>&1
echo "rc=$?"
echo $((a b)) 2>&1
echo "rc=$?"
echo $(( 3 = 4 )) 2>&1
echo "rc=$?"
echo $((2#12)) 2>&1
echo "rc=$?"
echo $((0x)) 2>&1
echo "rc=$?"
echo $((1 ? 2)) 2>&1
echo "rc=$?"
echo $(( (1+2 )) 2>&1
echo "rc=$?"
