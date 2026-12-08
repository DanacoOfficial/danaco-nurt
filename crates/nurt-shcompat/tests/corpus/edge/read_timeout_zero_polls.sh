read -t 0 x < /dev/null; echo "rc=$?"
echo hi | { read -t 0 x; echo "rc=$?"; }
