while false; do :; done
echo "rc=$?"
i=0
while [ $i -lt 2 ]; do i=$((i+1)); (exit 5); done
echo "rc=$?"
