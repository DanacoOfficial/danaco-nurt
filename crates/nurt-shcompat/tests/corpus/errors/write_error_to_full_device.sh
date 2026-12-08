echo hi > /dev/full
echo "rc=$?"
printf 'x' > /dev/full
echo "rc=$?"
