for i in 1; do break x; done
echo "rc=$?"
for i in 1; do break 0; done
echo "rc=$?"
