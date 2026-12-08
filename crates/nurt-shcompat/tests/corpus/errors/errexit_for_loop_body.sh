set -e
for i in 1 2 3; do echo "i=$i"; [ $i = 2 ] && false; echo "end of $i"; done
echo "not reached"
