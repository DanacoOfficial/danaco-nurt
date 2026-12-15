read -t 0 x < /dev/null; echo "rc=$?"
echo hi | { sleep 0.3; read -t 0 x; echo "rc=$?"; }
