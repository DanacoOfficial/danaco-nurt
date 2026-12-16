sleep 0.05 & sleep 0.05 &
jobs | wc -l | tr -d ' '
wait %1; echo "rc=$?"
wait %2; echo "rc=$?"
wait %9 2>&1; echo "rc=$?"
kill %9 2>&1; echo "rc=$?"
