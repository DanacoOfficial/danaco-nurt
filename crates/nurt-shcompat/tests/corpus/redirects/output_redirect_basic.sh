echo hello > out.txt
cat out.txt
echo again > out.txt
cat out.txt
echo more >> out.txt
cat out.txt
echo "$(<out.txt)"
